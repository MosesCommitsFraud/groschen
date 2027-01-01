//! The way of a receipt: gather what there is, ask the AI, check, ask once more, decide.

use crate::ask::{self, Answer};
use crate::check::{self, Judged, Origin, Paper};
use crate::hints::{About, hints};
use crate::till::{self, Till};
use crate::xml::{self, Invoice};
use crate::picture::{Prepared, Refused};
use crate::{Context, Files, Problem, apart, pdf, picture, text};
use groschen_link::ai::{AiAnswer, AiError, AiServer, Picture, Question};
use groschen_model::rules::{self, Found};
use groschen_model::{Field, Mark, Receipt};
use serde_json::Value;
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, SemaphorePermit};

/// Small models on small machines take their time, above all with pictures.
const PATIENCE: Duration = Duration::from_secs(300);
/// After this long only what was already read is checked: the second looks are not worth losing the first one for.
const ENOUGH: Duration = Duration::from_secs(480);
const MAX_PICTURES: usize = 6;
/// A PDF with text needs its pictures only for the layout.
const WITH_TEXT: usize = 2;

/// Larger ones are not even loaded.
const MAX_FILE: u64 = 40 * 1024 * 1024;
const TOO_LARGE: &str = "Die Datei ist zu groß zum Auslesen.";
const TOO_MANY_PIXELS: &str = "Das Bild hat zu viele Bildpunkte zum Auslesen.";
const UNREADABLE: &str = "Diese Datei lässt sich nicht lesen.";

/// Files are loaded and unpacked one at a time, whatever the server is doing: there is not much memory.
static ONE: Semaphore = Semaphore::const_new(1);

#[derive(Default)]
struct Material {
    paper: Paper,
    pictures: Vec<Vec<u8>>,
    tills: Vec<Till>,
    invoice: Option<Invoice>,
    /// Files that are not there.
    missing: bool,
    /// Why there is nothing from a file.
    refused: Option<&'static str>,
}

impl Material {
    fn look(&mut self, p: Result<Prepared, Refused>) -> usize {
        let p = p.unwrap_or_else(|e| {
            self.refused = Some(if e == Refused::TooLarge { TOO_MANY_PIXELS } else { UNREADABLE });
            Prepared::default()
        });
        self.add_codes(&p.codes);
        let n = p.parts.len();
        self.pictures.extend(p.parts);
        n
    }

    fn add_codes(&mut self, codes: &[String]) {
        for t in codes.iter().filter_map(|c| till::parse(c)) {
            if !self.tills.contains(&t) {
                self.tills.push(t);
            }
        }
    }
}

async fn heavy<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let one = ONE.acquire().await.ok()?;
    run(one, work).await
}

/// Nobody else gets his turn before the work has really ended, even if nobody waits for it any more.
async fn run<T: Send + 'static>(one: SemaphorePermit<'static>, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let work = move || {
        let _one = one;
        work()
    };
    tokio::task::spawn_blocking(work).await.ok()
}

/// What is in a file that the person has handed in.
enum Inside {
    Pdf(Option<pdf::Content>),
    Xml(Option<Invoice>),
    Picture(Result<Prepared, Refused>),
    /// Not looked at: the device has sent its pages.
    Other,
}

/// None: it is not there.
async fn open(files: &dyn Files, id: &str, work: impl FnOnce(Vec<u8>) -> Inside + Send + 'static) -> Option<Inside> {
    let one = ONE.acquire().await.ok()?;
    let data = files.load(id)?;
    run(one, move || work(data)).await
}

fn is_pdf(data: &[u8]) -> bool {
    data[..data.len().min(1024)].windows(5).any(|w| w == b"%PDF-")
}

fn is_xml(data: &[u8]) -> bool {
    let start: Vec<u8> = data.iter().take(100).copied().filter(|b| !b.is_ascii_whitespace() && *b != 0 && b.is_ascii()).collect();
    start.first() == Some(&b'<')
}

async fn gather(receipt: &Receipt, files: &dyn Files) -> Material {
    let mut m = Material::default();
    let mut printed = true;
    let mut add_text = |m: &mut Material, t: &str, by_pdf: bool| {
        if !t.trim().is_empty() {
            printed &= by_pdf;
            m.paper.origin = if printed { Origin::Printed } else { Origin::Recognised };
            m.paper.text.push_str(t.trim());
            m.paper.text.push('\n');
        }
    };
    for (i, f) in receipt.files.iter().enumerate() {
        m.add_codes(&f.codes);
        let look = m.tills.is_empty();
        // every file gets its share, so that a long first one does not hide the others
        let mut room = ((MAX_PICTURES - m.pictures.len().min(MAX_PICTURES)) / (receipt.files.len() - i).min(MAX_PICTURES)).max(usize::from(m.pictures.len() < MAX_PICTURES));
        let mut text_done = false;
        let bare = f.pages.is_empty();
        let work = move |data: Vec<u8>| match () {
            _ if is_pdf(&data) => Inside::Pdf(apart::read(data)),
            _ if is_xml(&data) => Inside::Xml(xml::parse(&data)),
            _ if bare => Inside::Picture(picture::prepare(&data, room, look)),
            _ => Inside::Other,
        };
        let inside = if f.size > MAX_FILE { Some(Inside::Other) } else { open(files, &f.id, work).await };
        match inside {
            None => m.missing = true,
            Some(Inside::Pdf(c)) => {
                if c.is_none() {
                    m.refused = Some(UNREADABLE);
                }
                let c = c.unwrap_or_default();
                if m.invoice.is_none() {
                    m.invoice = c.xml.iter().find_map(|x| xml::parse(x));
                }
                // a scan may have a few characters of the scanner on it
                if c.text.chars().filter(|c| c.is_alphanumeric()).count() >= 30 && !text::amounts(&c.text, "").is_empty() {
                    add_text(&mut m, &c.text, true);
                    text_done = true;
                    room = room.min(WITH_TEXT);
                }
            }
            Some(Inside::Xml(i)) => m.invoice = m.invoice.take().or(i),
            Some(Inside::Picture(p)) => _ = m.look(p),
            Some(Inside::Other) if f.size > MAX_FILE => m.refused = Some(TOO_LARGE),
            Some(Inside::Other) => {}
        }
        if !text_done {
            add_text(&mut m, &f.text, false);
        }
        // the beginning and the end say the most
        let n = f.pages.len();
        let keep = |i: usize| n <= room || i + 1 < room || i + 1 == n;
        let mut left = room;
        for (_, p) in f.pages.iter().enumerate().filter(|(i, _)| room > 0 && keep(*i)) {
            if p.size > MAX_FILE {
                m.refused = Some(TOO_LARGE);
                continue;
            }
            let (share, look) = (if n == 1 { left } else { left.min(1) }, m.tills.is_empty());
            match open(files, &p.id, move |data| Inside::Picture(picture::prepare(&data, share, look))).await {
                Some(Inside::Picture(p)) => left -= m.look(p).min(left),
                _ => m.missing = true,
            }
        }
    }
    m.pictures.truncate(MAX_PICTURES);
    m
}

fn jpegs(list: &[Vec<u8>]) -> Vec<Picture> {
    list.iter().map(|d| Picture { kind: "image/jpeg".into(), data: d.clone() }).collect()
}

/// The same pictures, changed a little.
async fn views(list: &[Vec<u8>], scale: f32) -> Vec<Picture> {
    let list = list.to_vec();
    heavy(move || jpegs(&list.iter().filter_map(|p| picture::other_view(p, scale)).collect::<Vec<_>>())).await.unwrap_or_default()
}

/// Whoever answers questions: the AI, or a test.
pub trait Ai: Sync {
    fn answer(&self, q: &Question) -> impl Future<Output = Result<AiAnswer, AiError>> + Send;
}

impl Ai for AiServer {
    fn answer(&self, q: &Question) -> impl Future<Output = Result<AiAnswer, AiError>> + Send {
        self.ask(q, PATIENCE)
    }
}

/// An answer, and the question that led to it: maybe without the pictures.
struct Reply {
    data: Value,
    model: String,
    question: Question,
}

async fn ask(ai: &impl Ai, q: Question) -> Result<Reply, AiError> {
    let a = ai.answer(&q).await?;
    Ok(Reply { data: a.data, model: a.model, question: q })
}

/// The main question, in the form this model can take.
async fn first(ai: &impl Ai, receipt: &Receipt, ctx: &Context, m: &Material) -> Result<Reply, AiError> {
    let t = &m.paper.text;
    let e = match ask(ai, ask::question(receipt, ctx, t, jpegs(&m.pictures))).await {
        Err(e @ (AiError::Blind | AiError::Failed(_))) if !m.pictures.is_empty() => e,
        r => return r,
    };
    if !t.is_empty() {
        return ask(ai, ask::question(receipt, ctx, t, vec![])).await;
    }
    match e {
        // too much at once, for the server or for the model
        AiError::Failed(_) => ask(ai, ask::question(receipt, ctx, t, views(&m.pictures, 0.6).await)).await,
        e => Err(e),
    }
}

fn problem(e: AiError) -> Problem {
    match e {
        AiError::Unreachable(e) => Problem::Later(e),
        AiError::Blind => Problem::Never("Das Modell kann keine Bilder lesen, und auf dem Beleg wurde kein Text erkannt.".into()),
        AiError::Failed(e) => Problem::Never(e),
    }
}

/// Asks once more when something does not fit together, and keeps the better of the two.
async fn settle(ai: &impl Ai, start: Instant, r: &Reply, a: Answer, receipt: &Receipt, ctx: &Context, judge: impl Fn(&Answer) -> Judged) -> (Answer, Judged) {
    let j = judge(&a);
    let wrong: Vec<String> = j.wrong.iter().filter(|(f, _)| matches!(f, Field::Gross | Field::Date | Field::Taxes | Field::Currency | Field::Tip)).map(|(_, w)| w.clone()).collect();
    if wrong.is_empty() || start.elapsed() > ENOUGH {
        return (a, j);
    }
    let Ok(second) = ask(ai, ask::again(&r.question, &a, &j.fields.currency, &wrong)).await else { return (a, j) };
    let b = ask::answer(&second.data, receipt, ctx);
    let k = judge(&b);
    if k.badness() < j.badness() { (b, k) } else { (a, j) }
}

pub async fn read(receipt: &Receipt, files: &dyn Files, ctx: &Context, ai: Option<&impl Ai>) -> Result<Found, Problem> {
    let start = Instant::now();
    if receipt.files.is_empty() {
        if receipt.spoken.trim().is_empty() {
            return Err(Problem::Never("Es gibt nichts zu lesen.".into()));
        }
        let Some(ai) = ai else {
            let j = check::dictated(&by_ear(receipt, ctx), receipt, ctx);
            return Ok(found(receipt, ctx, j, String::new(), &About::default()));
        };
        let r = ask(ai, ask::dictated(receipt, ctx)).await.map_err(problem)?;
        let a = ask::answer(&r.data, receipt, ctx);
        let (_, j) = settle(ai, start, &r, a, receipt, ctx, |a| check::dictated(a, receipt, ctx)).await;
        return Ok(found(receipt, ctx, j, r.model, &About::default()));
    }

    let mut m = gather(receipt, files).await;
    if let Some(i) = &m.invoice {
        // the values are there; without the AI only the category and the like are missing
        let (mut a, mut model) = (Answer::default(), String::new());
        if let Some(ai) = ai
            && let Ok(r) = ask(ai, ask::about(receipt, ctx, &format!("{}\n{}\n{}", i.merchant, i.items.join("\n"), m.paper.text))).await
        {
            (a, model) = (ask::answer(&r.data, receipt, ctx), r.model);
        }
        let j = check::invoice(i, &a, &m.paper, receipt, ctx);
        let about = About { text: &m.paper.text, recipient: &i.recipient, tax_number: &i.tax_number, confirmed: false };
        return Ok(found(receipt, ctx, j, model, &about));
    }
    if m.pictures.is_empty() && m.paper.text.is_empty() && m.tills.is_empty() {
        return Err(if m.missing { Problem::Later("Die Datei ist noch nicht vollständig da.".into()) } else { Problem::Never(m.refused.unwrap_or(UNREADABLE).into()) });
    }
    // the code of the till alone is worth something
    let by_code = || {
        let j = check::judge(&Answer::default(), &m.paper, &m.tills, receipt, ctx);
        found(receipt, ctx, j, String::new(), &About { text: &m.paper.text, ..Default::default() })
    };
    let ai = match ai {
        Some(ai) => ai,
        None if !m.tills.is_empty() => return Ok(by_code()),
        // a person fills it in and has the picture beside it; only what the files say by themselves is left to say
        None => return Ok(Found { hints: hints(receipt, &About { text: &m.paper.text, ..Default::default() }, ctx), ..Default::default() }),
    };
    let r = match first(ai, receipt, ctx, &m).await {
        Ok(r) => r,
        Err(AiError::Blind | AiError::Failed(_)) if !m.tills.is_empty() => return Ok(by_code()),
        Err(e) => return Err(problem(e)),
    };
    let saw = !r.question.pictures.is_empty();
    m.paper.independent = saw && m.paper.origin != Origin::Nothing;
    let a = ask::answer(&r.data, receipt, ctx);
    // nothing to compare the picture with: let it be copied, and compare with that
    if saw
        && start.elapsed() < ENOUGH
        && m.tills.is_empty()
        && text::amounts(&m.paper.text, &a.currency).is_empty()
        && let Ok(c) = ask(ai, ask::copy(views(&m.pictures, 0.85).await)).await
    {
        let lines = ask::lines(&c.data);
        if !lines.trim().is_empty() {
            m.paper = Paper { text: format!("{}\n{lines}", m.paper.text), origin: Origin::Copied, independent: false };
        }
    }
    let (a, mut j) = settle(ai, start, &r, a, receipt, ctx, |a| check::judge(a, &m.paper, &m.tills, receipt, ctx)).await;
    // only now: both readings would have this doubt, and it must not hide which one is better
    if m.paper.origin == Origin::Copied {
        j.only_seen_by_ai();
    }
    let about = About { text: &m.paper.text, recipient: &a.recipient, tax_number: &a.tax_number, confirmed: j.confirmed };
    Ok(found(receipt, ctx, j, r.model, &about))
}

/// What can be heard without an AI: the words as they were said, and the amount if there was just one.
fn by_ear(receipt: &Receipt, ctx: &Context) -> Answer {
    let said = crate::spoken::listen(&receipt.spoken, ask::created(receipt, ctx));
    let what = receipt.spoken.split_whitespace().collect::<Vec<_>>().join(" ");
    let what = if what.chars().count() > 80 { what.chars().take(79).chain(['…']).collect() } else { what };
    Answer { what, gross: if let [one] = said.amounts[..] { Some(one) } else { None }, ..Default::default() }
}

fn found(receipt: &Receipt, ctx: &Context, j: Judged, model: String, about: &About) -> Found {
    let holder = Receipt { fields: j.fields, ..Default::default() };
    // what is not there any more is emptied, except what was preset
    let values = Field::ALL.into_iter().filter(|f| *f != Field::Person && (*f != Field::CostCenter || !holder.fields.cost_center.is_empty()));
    let values = values.map(|f| (holder.get(f), j.marks.get(&f).cloned().unwrap_or(Mark::default()))).collect();
    let mut out = Found { values, hints: vec![], model };
    let (after, _) = rules::take(receipt, &out, 0, &ctx.lists);
    out.hints = hints(&after, about, ctx);
    out
}
