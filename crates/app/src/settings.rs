//! The settings: a window of their own over the page, with their parts and a search on the left. How the app looks and
//! behaves here, the AI, one's own access and devices, and for admins the company.

use crate::desk::{Desk, Drag as _, Page};
use crate::people::device_row;
use crate::shell::{entry, glyph, label};
use crate::theme::{Look as _, PANEL, RADIUS, TITLE_BAR, Type as _, alpha, glide};
use crate::ui::*;
use crate::update::Update;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::link::proto::{Account, Admin, AiState, Device, Job, Stored};
use groschen_model::{Deletable, Policy, format, rates};
use std::cell::Cell;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    General,
    Look,
    Ai,
    Access,
    Devices,
    Storage,
    Company,
    Keys,
    About,
}

impl Part {
    /// In their groups, as they stand on the left.
    pub fn groups(admin: bool) -> Vec<(&'static str, Vec<Part>)> {
        let mut g = vec![("Groschen", vec![Part::General, Part::Look, Part::Ai]), ("Persönlich", vec![Part::Access, Part::Devices, Part::Storage])];
        if admin {
            g.push(("Firma", vec![Part::Company]));
        }
        g.push(("Hilfe", vec![Part::Keys, Part::About]));
        g
    }

    pub fn name(self) -> &'static str {
        match self {
            Part::General => "Allgemein",
            Part::Access => "Zugang",
            Part::Devices => "Geräte",
            Part::Look => "Darstellung",
            Part::Ai => "KI",
            Part::Storage => "Speicher",
            Part::Company => "Verwaltung",
            Part::Keys => "Tastatur",
            Part::About => "Über Groschen",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Part::General => "sliders-horizontal",
            Part::Access => "key",
            Part::Devices => "desktop",
            Part::Look => "circle-half",
            Part::Ai => "cpu",
            Part::Storage => "hard-drives",
            Part::Company => "buildings",
            Part::Keys => "keyboard",
            Part::About => "info",
        }
    }
}

pub struct Settings {
    pub open: bool,
    pub part: Part,
    /// What had the keyboard before.
    back: Option<FocusHandle>,
    /// Counts how often they were opened, so that they fade in each time.
    times: usize,
    search: Entity<InputState>,
    scroll: ScrollHandle,
    /// The section to scroll to once its part is drawn.
    jump: Cell<Option<&'static str>>,
    /// The section that was found last lights up once.
    lit: Option<(&'static str, usize)>,
    devices: Option<Vec<Device>>,
    account: Option<Account>,
    ai: Option<AiState>,
    /// What can be recorded with.
    microphones: Vec<String>,
    /// What the files here take, and how much of it can be fetched again.
    room: Option<(Stored, Stored)>,
    /// Why the server did not say.
    problem: Option<String>,
    /// Something is being changed at the server.
    busy: bool,
    _sub: Subscription,
}

impl Settings {
    pub fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Suchen"));
        let sub = cx.subscribe_in(&search, window, |this, i, e: &InputEvent, w, cx| match e {
            InputEvent::PressEnter { .. } => {
                let q = i.read(cx).value().to_string();
                if let Some(h) = hits(&q, this.state.me.admin).first() {
                    this.show_hit(h, w, cx);
                }
            }
            _ => cx.notify(),
        });
        Self { open: false, part: Part::default(), back: None, times: 0, search, scroll: ScrollHandle::new(), jump: Cell::new(None), lit: None, devices: None, account: None, ai: None, microphones: vec![], room: None, problem: None, busy: false, _sub: sub }
    }
}

/// After how long devices let go of what the server has.
const FREE: [(&str, Option<u16>); 4] = [("Nie", None), ("7 Tage", Some(7)), ("30 Tage", Some(30)), ("90 Tage", Some(90))];
/// What can be dictated in; the last one lets the model find out.
const LANGUAGES: [(&str, &str); 8] = [("de", "Deutsch"), ("en", "Englisch"), ("fr", "Französisch"), ("it", "Italienisch"), ("es", "Spanisch"), ("pl", "Polnisch"), ("tr", "Türkisch"), (ANY, "Automatisch erkennen")];
/// Stands for "nothing chosen" in a menu.
const ANY: &str = "auto";
const PROJECT: &str = "https://github.com/MosesCommitsFraud/groschen";

/// The largest the window gets, and how wide its rows.
const WIDTH: f32 = 1000.;
const HEIGHT: f32 = 740.;
const COLUMN: f32 = 680.;
const NAV: f32 = 212.;
/// Only the icons of the parts.
const NAV_SMALL: f32 = 48.;
/// From this width of the whole window on the parts have their names.
const NAMES_FROM: f32 = 760.;
/// Below this the settings fill the window.
const FRAME_FROM: f32 = 640.;
/// Of every control that opens a list, so that they line up.
const SELECT: f32 = 230.;

/// Something that can be found: where it is, what it is called, and other words for it.
struct Hit {
    part: Part,
    section: &'static str,
    name: &'static str,
    words: &'static str,
    admin: bool,
}

const fn hit(part: Part, section: &'static str, name: &'static str, words: &'static str) -> Hit {
    Hit { part, section, name, words, admin: false }
}

const fn for_admins(part: Part, section: &'static str, name: &'static str, words: &'static str) -> Hit {
    Hit { part, section, name, words, admin: true }
}

const HITS: &[Hit] = &[
    hit(Part::General, "Start", "Beim Start zeigen", "öffnen anfang übersicht belege"),
    for_admins(Part::General, "Prüfen", "Nächsten Beleg öffnen", "weiter automatisch"),
    for_admins(Part::General, "Prüfen", "Belege aller schützen", "windows hello touch id sperre sicherheit"),
    hit(Part::General, "Zusammenstellen", "Format", "export pdf zip excel"),
    hit(Part::General, "Zusammenstellen", "Ordner", "export speicherort pfad"),
    hit(Part::Look, "Farbschema", "Farbschema", "hell dunkel system theme farben modus nacht design"),
    hit(Part::Look, "Oberfläche", "Schriftgröße", "text größer kleiner zoom lesbar"),
    hit(Part::Look, "Oberfläche", "Animationen", "bewegung ruhig"),
    hit(Part::Look, "Oberfläche", "Leiste links", "seitenleiste symbole einklappen schmal"),
    hit(Part::Ai, "Belege", "Meine Belege lesen lassen", "ki auslesen ausschalten"),
    for_admins(Part::Ai, "Modelle", "Modell zum Lesen", "ki sprachmodell auswahl"),
    for_admins(Part::Ai, "Modelle", "Modell für Fragen", "ki chat auswahl"),
    for_admins(Part::Ai, "Modelle", "Modell für Diktate", "ki whisper spracherkennung auswahl"),
    hit(Part::Ai, "Diktieren", "Gesprochene Sprache", "deutsch englisch diktat"),
    hit(Part::Ai, "Diktieren", "Mikrofon", "aufnahme headset diktat"),
    hit(Part::Access, "Wiederherstellung", "Wiederherstellungsschlüssel", "verloren passwort code"),
    hit(Part::Access, "Abmelden", "Dieses Gerät trennen", "abmelden ausloggen löschen"),
    hit(Part::Devices, "Meine Geräte", "Gerät hinzufügen", "iphone handy qr code koppeln"),
    hit(Part::Devices, "Abgleich", "Jetzt abgleichen", "synchronisieren server verbindung offline"),
    hit(Part::Storage, "Belege und Dateien", "Speicherplatz", "größe mb dateien freigeben"),
    for_admins(Part::Company, "Personen", "Jemanden einladen", "mitarbeiter code firmencode"),
    for_admins(Part::Company, "Listen", "Kategorien", "liste bearbeiten"),
    for_admins(Part::Company, "Listen", "Kostenstellen", "liste bearbeiten"),
    for_admins(Part::Company, "Listen", "Kunden und Projekte", "liste bearbeiten"),
    for_admins(Part::Company, "Listen", "Spesensätze", "tagegeld verpflegung übernachtung"),
    for_admins(Part::Company, "Löschen und Speicher", "Eigene Belege und Reisen löschen", "rechte erlauben"),
    for_admins(Part::Company, "Löschen und Speicher", "Platz auf Geräten freigeben", "speicher tage"),
    hit(Part::Keys, "Überall", "Tastenkürzel", "shortcut tastatur strg"),
    hit(Part::About, "", "Version", "update neu aktualisieren"),
    hit(Part::About, "Mehr", "Anleitung", "hilfe handbuch"),
    hit(Part::About, "Mehr", "Fehler melden", "problem support"),
    hit(Part::About, "Mehr", "Quelltext und Lizenzen", "github open source mit"),
];

/// What has every word of the query, names that begin with it first.
fn hits(query: &str, admin: bool) -> Vec<&'static Hit> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let mut found: Vec<&Hit> = HITS
        .iter()
        .filter(|h| admin || !h.admin)
        .filter(|h| {
            let all = format!("{} {} {} {}", h.name, h.section, h.part.name(), h.words).to_lowercase();
            q.split_whitespace().all(|w| all.contains(w))
        })
        .collect();
    found.sort_by_key(|h| {
        let name = h.name.to_lowercase();
        if name.starts_with(&q) { 0 } else if name.contains(&q) { 1 } else { 2 }
    });
    found
}

/// What is set on the left, in a few words what it means where the name does not say it, and on the right the control.
/// Where both do not fit, the control goes below.
fn setting(name: impl Into<SharedString>, note: impl Into<SharedString>, control: impl IntoElement, cx: &App) -> Div {
    let (name, note) = (name.into(), note.into());
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(24.))
        .gap_y(px(8.))
        .min_h(px(52.))
        .px(px(16.))
        .py(px(9.))
        .child(div().flex_1().min_w(px(150.)).child(name).when(!note.is_empty(), |d| d.child(div().small().text_color(cx.look().muted).child(note))))
        .child(div().flex().flex_shrink_0().max_w_full().items_center().gap(px(8.)).child(control))
}

/// Something that can only be read.
fn fact(name: impl Into<SharedString>, note: impl Into<SharedString>, value: impl Into<SharedString>, cx: &App) -> Div {
    setting(name, note, div().digits().text_color(cx.look().mid).child(value.into()), cx)
}

/// Opens an address; the whole row can be clicked.
fn link(id: &'static str, name: &'static str, note: &'static str, to: String, cx: &App) -> Div {
    let t = cx.look().clone();
    div().child(
        setting(name, note, icon("arrow-square-out").text_color(t.muted), cx).id(id).rounded(px(PANEL - 1.)).cursor_pointer().tab_index(0).role(Role::Link).aria_label(name).hover(|s| s.bg(t.hover)).focus_visible(|s| s.bg(t.hover)).on_click(move |_, _, cx| cx.open_url(&to)),
    )
}

/// What belongs together, under its name.
pub struct Section {
    title: &'static str,
    action: Option<AnyElement>,
    body: Div,
}

pub fn bare(title: &'static str, body: Div) -> Section {
    Section { title, action: None, body }
}

pub fn section(title: &'static str, rows: Vec<Div>, cx: &App) -> Section {
    bare(title, card(rows, cx))
}

/// A control that opens a list; `key` is what the list is opened under.
fn select(key: &'static str, anchor: Canvas<()>, text: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    button(key, Kind::Plain, cx).relative().w(px(SELECT)).justify_between().font_weight(FontWeight::NORMAL).child(anchor).child(div().min_w_0().truncate().child(text.into())).child(icon("caret-down").size(px(12.)).text_color(cx.look().muted))
}

/// On or off, at once.
fn switch(id: &'static str, name: &'static str, on: bool, cx: &App) -> Stateful<Div> {
    let t = cx.look().clone();
    let (ground, line) = if on { (t.primary, t.primary_line) } else { (t.selected, t.line_strong) };
    div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .w(px(34.))
        .h(px(20.))
        .p(px(2.))
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(line)
        .bg(ground)
        .cursor_pointer()
        .tab_index(0)
        .role(Role::Switch)
        .aria_label(name)
        .focus_visible(|s| s.border_color(t.ink))
        .when(on, |d| d.justify_end())
        .child(div().size(px(14.)).rounded_full().bg(if on { t.on_primary } else if t.dark { t.mid } else { t.faint }))
}

fn many(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// "30 Tagen"
fn days(n: u16) -> String {
    many(n.into(), "Tag", "Tagen")
}

/// "Vor 5 Minuten"
fn ago(at: i64, now: i64) -> String {
    match now - at {
        s if s < 60 => "Gerade eben".into(),
        s if s < 3600 => format!("Vor {}", many(s as usize / 60, "Minute", "Minuten")),
        s if s < 24 * 3600 => format!("Vor {}", many(s as usize / 3600, "Stunde", "Stunden")),
        _ => format::date(groschen_model::overview::local_day(at)),
    }
}

impl Desk {
    /// Everything only the server or the disk knows. What was there stays until the answer comes.
    pub fn load_settings(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let disk = client.clone();
            let room = cx.background_spawn(async move { disk.room() }).await;
            this.update(cx, |this, cx| {
                this.settings.room = Some(room);
                cx.notify();
            })
            .ok();
            let (devices, account, ai) = futures::join!(client.devices(), client.account(), client.ai_state());
            this.update(cx, |this, cx| {
                let s = &mut this.settings;
                s.problem = None;
                match devices {
                    Ok(d) => s.devices = Some(d),
                    Err(e) => s.problem = Some(e.to_string()),
                }
                match account {
                    Ok(a) => s.account = Some(a),
                    Err(e) => s.problem = Some(e.to_string()),
                }
                match ai {
                    Ok(a) => s.ai = Some(a),
                    Err(e) => s.problem = Some(e.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn open_settings(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.part = part;
        self.settings.scroll.set_offset(point(px(0.), px(0.)));
        if !self.settings.open {
            self.take_everything(window, cx);
            let s = &mut self.settings;
            (s.open, s.back, s.lit) = (true, window.focused(cx), None);
            s.times += 1;
            s.search.update(cx, |i, cx| i.set_value("", window, cx));
            window.focus(&self.focus, cx);
            self.load_settings(cx);
            self.look_for_microphones(cx);
        }
        cx.notify();
    }

    pub fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.settings.open) {
            match self.settings.back.take() {
                Some(b) => window.focus(&b, cx),
                None => window.focus(&self.focus, cx),
            }
            cx.notify();
        }
    }

    /// Types into the search, for the preview.
    pub fn look_for_setting(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.search.update(cx, |i, cx| i.set_value(text.to_string(), window, cx));
    }

    /// Strg F while they are open.
    pub fn find_setting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.search.update(cx, |i, cx| i.focus(window, cx));
    }

    /// Esc: first out of the search, then out of the settings.
    pub fn leave_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.search.read(cx).value().is_empty() {
            return self.close_settings(window, cx);
        }
        self.settings.search.update(cx, |i, cx| i.set_value("", window, cx));
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn show_hit(&mut self, h: &'static Hit, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(h.part, window, cx);
        let s = &mut self.settings;
        s.search.update(cx, |i, cx| i.set_value("", window, cx));
        s.jump.set(Some(h.section));
        s.lit = Some((h.section, s.lit.map_or(0, |l| l.1 + 1)));
        window.focus(&self.focus, cx);
    }

    /// The system may take a moment to name them.
    fn look_for_microphones(&mut self, cx: &mut Context<Self>) {
        if self.client.is_demo() {
            self.settings.microphones = vec!["Mikrofonarray".into(), "Headset".into()];
            return;
        }
        cx.spawn(async move |this, cx| {
            let found = cx.background_spawn(async { crate::record::microphones() }).await;
            this.update(cx, |this, cx| {
                this.settings.microphones = found;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The server is asked again once it can be reached.
    pub fn retry_settings(&mut self, cx: &mut Context<Self>) {
        if self.state.online && self.settings.problem.take().is_some() {
            self.load_settings(cx);
        }
    }

    /// Does something at the server, says what went wrong, and shows everything as it is then.
    fn at_server<F>(&mut self, done: &'static str, work: F, cx: &mut Context<Self>)
    where
        F: Future<Output = Result<(), groschen_client::ClientError>> + 'static,
    {
        if std::mem::replace(&mut self.settings.busy, true) {
            return;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let r = work.await;
            this.update(cx, |this, cx| {
                this.settings.busy = false;
                match r {
                    Ok(()) if done.is_empty() => {}
                    Ok(()) => this.say(done, cx),
                    Err(e) => this.say(e.to_string(), cx),
                }
                this.load_settings(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn add_device(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn_in(window, async move |this, cx| {
            let code = client.new_code().await;
            this.update_in(cx, |this, w, cx| match code {
                Ok((c, seconds)) => this.show_code("Gerät hinzufügen", "Mit Groschen auf dem anderen Gerät scannen oder dort einfügen. Es zeigt dann dieselben Belege.", c, Some(seconds), w, cx),
                Err(e) => this.say(e.to_string(), cx),
            })
            .ok();
        })
        .detach();
    }

    fn remove_device(&mut self, id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.at_server("Gerät abgemeldet", async move { client.remove_device(&id).await }, cx);
    }

    fn show_key(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        self.show_secret("Wiederherstellungsschlüssel", "Bewahre ihn auf wie ein Passwort, nicht nur auf diesem Computer. Auf einem neuen Gerät fügst du ihn statt eines Codes ein.", key, window, cx);
    }

    fn make_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.settings.busy, true) {
            return;
        }
        let client = self.client.clone();
        cx.spawn_in(window, async move |this, cx| {
            let key = client.new_recovery_key().await;
            this.update_in(cx, |this, w, cx| {
                this.settings.busy = false;
                match key {
                    Ok(k) => this.show_key(k, w, cx),
                    Err(e) => this.say(e.to_string(), cx),
                }
                this.load_settings(cx);
            })
            .ok();
        })
        .detach();
    }

    fn delete_everything(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn_in(window, async move |this, cx| {
            let done = client.delete_all().await;
            this.update_in(cx, |this, w, cx| {
                if let Err(e) = done {
                    this.say(e.to_string(), cx);
                }
                this.refresh(w, cx);
            })
            .ok();
        })
        .detach();
    }

    fn free_room(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.at_server("Platz freigegeben", cx.background_spawn(async move { client.free_room() }), cx);
    }

    /// For everybody. Without a choice the server takes the one it was set up with, or the one that is running.
    fn choose_model(&mut self, job: Job, key: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ai) = self.settings.ai.clone() else { return };
        let (now, auto) = (chosen(&ai, job), nothing_chosen(job));
        let mut all = if job == Job::Listen { ai.speech_models } else { ai.models };
        // it may be switched off just now
        if !now.is_empty() && !all.contains(&now) {
            all.insert(0, now.clone());
        }
        let choices = std::iter::once(crate::popup::Choice::new(ANY, auto)).chain(all.into_iter().enumerate().map(|(i, m)| { let c = crate::popup::Choice::new(m.clone(), m); if i == 0 { c.line() } else { c } })).collect();
        self.choose(key, choices, if now.is_empty() { ANY } else { &now }, false, move |this, v, _, cx| {
            let (client, model) = (this.client.clone(), if v == ANY { String::new() } else { v.to_string() });
            // older servers know this one as well
            let order = if job == Job::Read { Admin::SetModel { model } } else { Admin::SetModelFor { job, model } };
            this.at_server("", async move { client.admin(order).await }, cx);
        }, window, cx);
    }

    fn choose_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choices = LANGUAGES.iter().map(|(id, name)| { let c = crate::popup::Choice::new(*id, *name); if *id == ANY { c.line() } else { c } }).collect();
        let now = self.prefs.speaks.clone();
        self.choose("speaks", choices, &now, false, |this, v, _, cx| this.prefer(|p| p.speaks = v.into(), cx), window, cx);
    }

    fn choose_microphone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.prefs.microphone.clone();
        let choices = std::iter::once(crate::popup::Choice::new(ANY, SYSTEM_MICROPHONE)).chain(self.settings.microphones.iter().enumerate().map(|(i, m)| { let c = crate::popup::Choice::new(m.clone(), m.clone()); if i == 0 { c.line() } else { c } })).collect();
        self.choose("microphone", choices, if now.is_empty() { ANY } else { &now }, false, |this, v, _, cx| this.prefer(|p| p.microphone = if v == ANY { String::new() } else { v.into() }, cx), window, cx);
    }

    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: None });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(l))) = asked.await else { return };
            this.update(cx, |this, cx| {
                this.prefs.export_dir = l.into_iter().next();
                this.prefs.save();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Changes something the app remembers here.
    pub fn prefer(&mut self, f: impl FnOnce(&mut crate::prefs::Prefs), cx: &mut Context<Self>) {
        f(&mut self.prefs);
        self.prefs.save();
        self.prefs.apply_motion(cx);
        cx.notify();
    }

    // ---- drawing

    fn part_sections(&self, width: f32, cx: &mut Context<Self>) -> Vec<Section> {
        match self.settings.part {
            Part::General => self.part_general(cx),
            Part::Look => self.part_look(width, cx),
            Part::Ai => self.part_ai(cx),
            Part::Access => self.part_access(cx),
            Part::Devices => self.part_devices(cx),
            Part::Storage => self.part_storage(cx),
            Part::Company => self.part_company(cx),
            Part::Keys => self.part_keys(cx),
            Part::About => self.part_about(cx),
        }
    }

    /// The parts, or what was found of them.
    fn settings_nav(&self, small: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.look().clone();
        let admin = self.state.me.admin;
        let query = self.settings.search.read(cx).value().to_string();
        if !small && !query.trim().is_empty() {
            let found = hits(&query, admin);
            if found.is_empty() {
                return vec![div().px(px(8.)).py(px(6.)).text_color(t.muted).child("Nichts gefunden").into_any_element()];
            }
            return found
                .into_iter()
                .enumerate()
                .map(|(i, h)| {
                    div()
                        .id(("hit", i))
                        .flex_shrink_0()
                        .px(px(8.))
                        .py(px(5.))
                        .rounded(px(RADIUS))
                        .cursor_pointer()
                        .when(i == 0, |d| d.bg(t.selected))
                        .hover(|s| s.bg(t.hover))
                        .child(div().truncate().child(h.name))
                        .child(div().truncate().small().text_color(t.muted).child(h.part.name()))
                        .on_click(cx.listener(move |this, _, w, cx| this.show_hit(h, w, cx)))
                        .into_any_element()
                })
                .collect();
        }
        let mut rows = vec![];
        for (i, (name, parts)) in Part::groups(admin).into_iter().enumerate() {
            if small && i > 0 {
                rows.push(div().h(px(13.)).flex_shrink_0().flex().flex_col().justify_center().child(rule(cx)).into_any_element());
            } else if !small {
                rows.push(div().flex_shrink_0().px(px(8.)).pt(px(if i == 0 { 6. } else { 16. })).pb(px(5.)).text_color(t.faint).child(meta(name)).into_any_element());
            }
            for p in parts {
                let on = self.settings.part == p;
                rows.push(entry(p.name(), on, small.then(|| p.name().to_string()), cx).child(glyph(p.icon(), if on { t.accent } else { t.muted })).when(!small, |d| d.child(label(p.name()))).on_click(cx.listener(move |this, _, w, cx| this.open_settings(p, w, cx))).into_any_element());
            }
        }
        rows
    }

    pub fn render_settings(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        if !self.settings.open {
            return None;
        }
        let t = cx.look().clone();
        let (vw, vh) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
        let (framed, small) = (vw >= FRAME_FROM, vw < NAMES_FROM);
        // the buttons of the window stay free
        let side = if framed { 24. } else { 0. };
        let (w, h) = ((vw - 2. * side).min(WIDTH), (vh - TITLE_BAR - side).min(HEIGHT));
        let nav = if small { NAV_SMALL } else { NAV };
        let edge = if small { 16. } else { 32. };
        let column = (w - nav - 2. - 2. * edge).min(COLUMN);
        let s = &self.settings;

        let sections = self.part_sections(column, cx);
        if let Some(to) = s.jump.take() {
            // the name of the part comes first
            match sections.iter().position(|x| x.title == to) {
                Some(i) if i > 0 => s.scroll.scroll_to_top_of_item(i + 1),
                _ => s.scroll.set_offset(point(px(0.), px(0.))),
            }
        }
        let sections = sections.into_iter().map(|x| {
            let glow = s.lit.filter(|l| l.0 == x.title).map(|l| {
                div().absolute().inset_0().rounded(px(PANEL)).border_1().border_color(t.accent).with_animation(("found", l.1), Animation::new(Duration::from_millis(1600)), |d, x| d.opacity(1. - x))
            });
            let head = (!x.title.is_empty()).then(|| div().flex().min_h(px(24.)).items_center().gap(px(10.)).px(px(2.)).child(div().flex_shrink_0().text_color(t.muted).child(meta(x.title))).child(div().flex_1().h(px(1.)).bg(t.line)).children(x.action));
            div().flex().flex_col().flex_shrink_0().gap(px(8.)).w(px(column)).children(head).child(x.body.relative().children(glow))
        });

        let focused = s.search.read(cx).focus_handle(cx).is_focused(window);
        let find = box_shell("settings-search", focused, cx).h(px(32.)).child(icon("magnifying-glass").text_color(t.muted)).child(div().flex_1().min_w_0().child(input(&s.search).appearance(false).px_0().body().aria_label("Einstellungen durchsuchen")));
        let nav = div()
            .flex()
            .flex_col()
            .w(px(nav))
            .h_full()
            .flex_shrink_0()
            .bg(t.side)
            .border_r_1()
            .border_color(t.line)
            .when(framed, |d| d.rounded_l(px(PANEL + 3.)))
            .when(!small, |d| d.child(div().flex_shrink_0().px(px(8.)).pt(px(10.)).pb(px(4.)).child(find)))
            .child(div().id("parts").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(1.)).px(px(if small { 7. } else { 8. })).py(px(if small { 10. } else { 4. })).children(self.settings_nav(small, cx)));
        let page = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                div()
                    .id("settings-page")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&s.scroll)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(26.))
                    .pt(px(20.))
                    .pb(px(40.))
                    .child(div().flex_shrink_0().w(px(column)).pr(px(72.)).headline().child(s.part.name()))
                    .children(sections),
            )
            .child(div().absolute().top(px(10.)).right(px(10.)).flex().items_center().gap(px(6.)).when(!small, |d| d.child(kbd("Esc", cx))).child(icon_button("settings-close", "x", "Schließen", cx).on_click(cx.listener(|this, _, w, cx| this.close_settings(w, cx)))));
        let body = div()
            .id("settings")
            .occlude()
            .flex()
            .w(px(w))
            .h(px(h))
            .flex_shrink_0()
            .overflow_hidden()
            .bg(t.surface)
            .border_color(t.line_strong)
            .map(|d| if framed { d.rounded(px(PANEL + 4.)).border_1().shadow(vec![BoxShadow { color: t.shadow, offset: point(px(0.), px(20.)), blur_radius: px(56.), spread_radius: px(-14.), inset: false }]) } else { d.border_t_1() })
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(nav)
            .child(page);
        let n = s.times;
        // what lies above the settings is still the bar of the window
        let bar = div().absolute().top_0().left_0().right_0().h(px(TITLE_BAR)).flex().child(div().flex_1().h_full().drag()).when(!cfg!(target_os = "macos"), |d| d.child(crate::shell::caption(window.is_maximized(), cx)));
        Some(
            div()
                .absolute()
                .inset_0()
                .child(
                    div()
                        .id("settings-back")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(alpha(t.dim, 1.15))
                        .flex()
                        .flex_col()
                        .items_center()
                        .pt(px(TITLE_BAR + ((vh - TITLE_BAR - side - h) * 0.4).max(0.)))
                        .on_click(cx.listener(|this, _, w, cx| this.close_settings(w, cx)))
                        .child(body.with_animation(("settings-in", n), Animation::new(Duration::from_millis(180)).with_easing(glide), |d, x| d.opacity(x).mt(px(6. * (1. - x))))),
                )
                .child(bar),
        )
    }

    fn part_general(&self, cx: &mut Context<Self>) -> Vec<Section> {
        let t = cx.look().clone();
        let me = cx.entity();
        let start = segments("start", &["Übersicht", "Belege"], self.prefs.start_receipts as usize, {
            let me = me.clone();
            move |i, _, cx| me.update(cx, |this, cx| this.prefer(|p| p.start_receipts = i == 1, cx))
        }, cx);
        let form = segments("form", &["PDF", "ZIP", "Excel"], self.prefs.export.min(2), move |i, _, cx| me.update(cx, |this, cx| this.prefer(|p| p.export = i, cx)), cx);
        let folder = self.prefs.export_dir.as_ref().map_or("Dokumente".to_string(), |d| d.file_name().map_or(d.display().to_string(), |n| n.to_string_lossy().into_owned()));
        let whole = self.prefs.export_dir.as_ref().map(|d| d.display().to_string());
        let folder = button("export-dir", Kind::Plain, cx).max_w(px(260.)).child(icon("folder-simple").size(px(15.)).text_color(t.muted)).child(div().min_w_0().truncate().child(folder)).when_some(whole, |b, w| b.tip(w)).on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx)));
        let mut all = vec![section("Start", vec![setting("Beim Start zeigen", "", start, cx)], cx)];
        if self.state.me.admin {
            let hello = if cfg!(target_os = "macos") { "Nur nach Touch ID zeigen" } else { "Nur nach Windows Hello zeigen" };
            all.push(section("Prüfen", vec![
                setting("Nächsten Beleg öffnen", "Sobald einer geprüft ist", switch("go-on", "Nächsten Beleg öffnen", self.prefs.go_on, cx).on_click(cx.listener(|this, _, _, cx| this.prefer(|p| p.go_on ^= true, cx))), cx),
                setting("Belege aller schützen", hello, switch("confirm-all", "Belege aller schützen", self.prefs.confirm_all, cx).on_click(cx.listener(|this, _, w, cx| this.toggle_confirm(w, cx))), cx),
            ], cx));
        }
        all.push(section("Zusammenstellen", vec![setting("Format", "Was zuerst vorgeschlagen wird", form, cx), setting("Ordner", "", folder, cx)], cx));
        all
    }

    fn part_look(&self, width: f32, cx: &mut Context<Self>) -> Vec<Section> {
        use crate::prefs::Letters;
        let me = cx.entity();
        let letters = segments("letters", &Letters::ALL.map(Letters::name), Letters::ALL.iter().position(|l| *l == self.prefs.letters).unwrap_or(1), {
            let me = me.clone();
            move |i, w, cx| me.update(cx, |this, cx| {
                this.prefer(|p| p.letters = Letters::ALL[i], cx);
                this.apply_theme(w, cx);
            })
        }, cx);
        let side = segments("side", &["Mit Namen", "Nur Symbole"], self.prefs.folded as usize, move |i, _, cx| me.update(cx, |this, cx| this.prefer(|p| p.folded = i == 1, cx)), cx);
        vec![
            bare("Farbschema", self.schemes(width, cx)),
            section("Oberfläche", vec![
                setting("Schriftgröße", "", letters, cx),
                setting("Leiste links", "", side, cx),
                setting("Animationen", "", switch("motion", "Animationen", !self.prefs.still, cx).on_click(cx.listener(|this, _, _, cx| this.prefer(|p| p.still ^= true, cx))), cx),
            ], cx),
        ]
    }

    fn part_access(&self, cx: &mut Context<Self>) -> Vec<Section> {
        let me = &self.state.me;
        let about = [self.state.company.clone(), if me.admin { "Admin" } else { "Mitarbeit" }.into(), self.state.lists.cost_center(&me.cost_center).map(String::from).unwrap_or_default()];
        let about = about.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        let card_of_mine = panel(cx).flex_row().items_center().gap(px(14.)).p(px(16.)).child(who(&me.id, &me.name, 44., cx)).child(div().flex_1().min_w_0().child(div().title().truncate().child(me.name.clone())).child(div().truncate().text_color(cx.look().muted).child(about)));
        let here = self.client.recovery_key();
        let made = self.settings.account.as_ref().and_then(|a| a.recovery);
        let note = match made {
            None => "Damit kommst du wieder an deine Belege, wenn alle Geräte weg sind".to_string(),
            Some(at) => format!("Erstellt am {}{}", format::date(groschen_model::overview::local_day(at)), if here.is_some() { "" } else { ", auf einem anderen Gerät" }),
        };
        let busy = self.settings.busy;
        let keys = div().flex().gap(px(8.)).map(|d| {
            if self.settings.account.is_none() {
                return d.child(self.pending(cx));
            }
            if made.is_none() {
                return d.child(disabled(button("make-key", Kind::Plain, cx), busy).child("Erstellen").on_click(cx.listener(|this, _, w, cx| this.make_key(w, cx))));
            }
            d.when_some(here, |d, k| d.child(button("show-key", Kind::Plain, cx).child("Zeigen").on_click(cx.listener(move |this, _, w, cx| this.show_key(k.clone(), w, cx)))))
                .child(disabled(button("renew-key", Kind::Plain, cx), busy).child("Erneuern").on_click(cx.listener(|this, _, w, cx| this.confirm("Schlüssel erneuern?", "Der bisherige Schlüssel gilt dann nicht mehr.", "Erneuern", |this, w, cx| this.make_key(w, cx), w, cx))))
        });
        let unsent = self.state.unsent.len();
        let t = cx.look().clone();
        let leave = button("disconnect", Kind::Plain, cx).child("Trennen").on_click(cx.listener(move |this, _, w, cx| {
            let text = match unsent {
                0 => "Die Belege bleiben auf dem Server und werden nur hier gelöscht.".to_string(),
                n => crate::connect::lost(n),
            };
            this.confirm("Dieses Gerät trennen?", text, "Trennen", |this, w, cx| this.leave(w, cx), w, cx)
        }));
        let text = if me.admin {
            "Deine Belege und Reisen verschwinden, und alle deine Geräte werden getrennt. Was schon geprüft ist, muss die Firma aufbewahren und bleibt dort. Das lässt sich nicht rückgängig machen."
        } else {
            "Deine Belege und Reisen verschwinden, soweit du sie löschen darfst, und alle deine Geräte werden getrennt. Der Rest bleibt auf dem Server. Das lässt sich nicht rückgängig machen."
        };
        let delete = button("delete-all", Kind::Plain, cx).text_color(t.danger).child("Alles löschen").on_click(cx.listener(move |this, _, w, cx| {
            this.confirm("Alles auf dem Server löschen?", text, "Löschen", |this, w, cx| this.delete_everything(w, cx), w, cx)
        }));
        let mut out = vec![setting("Dieses Gerät trennen", "", leave, cx)];
        if self.state.may_delete_all() {
            out.push(setting("Meine Daten auf dem Server", "", delete, cx));
        }
        vec![
            bare("", card_of_mine),
            section("Wiederherstellung", vec![setting("Wiederherstellungsschlüssel", note, keys, cx)], cx),
            section("Abmelden", out, cx),
        ]
    }

    /// In place of what only the server knows.
    fn pending(&self, cx: &App) -> AnyElement {
        let t = cx.look();
        if self.settings.problem.is_some() { div().text_color(t.muted).child("Nicht erreichbar").into_any_element() } else { spinner(16., t.muted).into_any_element() }
    }

    fn part_devices(&self, cx: &mut Context<Self>) -> Vec<Section> {
        let (s, now) = (&self.state, self.now());
        let again = disabled(button("sync", Kind::Plain, cx), self.settings.busy || s.syncing || !s.online).child("Jetzt abgleichen").on_click(cx.listener(|this, _, _, cx| {
            if !this.state.online {
                return;
            }
            let client = this.client.clone();
            this.at_server("", async move { client.sync().await }, cx);
        }));
        let waiting = (!s.unsent.is_empty()).then(|| format!("{} noch nicht gesendet", many(s.unsent.len(), "Änderung", "Änderungen")));
        let synced = if self.client.is_demo() { Some("Gerade eben".to_string()) } else { s.synced.map(|at| ago(at, now)) };
        // only what somebody can do something with: how it is connected is nobody's business
        let (state, note) = match (s.online, waiting) {
            (false, w) => ("Server nicht erreichbar".to_string(), w.unwrap_or_else(|| "Neues wird gesendet, sobald er wieder da ist".into())),
            (true, Some(w)) => (w, synced.unwrap_or_default()),
            (true, None) => ("Alles auf dem neuesten Stand".to_string(), synced.unwrap_or_default()),
        };
        let add = button("add-device", Kind::Plain, cx).child(icon("plus").size(px(13.))).child("Hinzufügen").on_click(cx.listener(|this, _, w, cx| this.add_device(w, cx)));
        let list = match &self.settings.devices {
            Some(l) => card(l.iter().enumerate().map(|(i, x)| {
                let (id, name) = (x.id.clone(), x.name.clone());
                device_row(x, now, cx).px(px(16.)).py(px(4.)).when(!x.this, |r| {
                    r.child(icon_button(("my-device", i), "trash", "Gerät abmelden", cx).on_click(cx.listener(move |this, _, w, cx| {
                        let id = id.clone();
                        this.confirm(format!("„{name}“ abmelden?"), "Das Gerät zeigt danach keine Belege mehr. Zum Anmelden ist ein neuer Code nötig.", "Abmelden", move |this, _, cx| this.remove_device(id.clone(), cx), w, cx)
                    })))
                })
            }).collect(), cx),
            None => card(vec![div().flex().min_h(px(52.)).px(px(16.)).items_center().child(self.pending(cx))], cx),
        };
        vec![Section { title: "Meine Geräte", action: Some(add.into_any_element()), body: list }, section("Abgleich", vec![setting(state, note, again, cx)], cx)]
    }

    fn part_ai(&self, cx: &mut Context<Self>) -> Vec<Section> {
        let t = cx.look().clone();
        let admin = self.state.me.admin;
        let Some(ai) = &self.settings.ai else {
            return vec![section("Belege", vec![setting("Meine Belege lesen lassen", "", self.pending(cx), cx)], cx)];
        };
        let mut all = vec![];
        if ai.there {
            let on = ai.on;
            let read = switch("ai-on", "Meine Belege lesen lassen", on, cx).when(self.settings.busy, |d| d.opacity(0.5)).on_click(cx.listener(move |this, _, _, cx| {
                let client = this.client.clone();
                this.at_server("", async move { client.set_ai(!on).await }, cx);
            }));
            let mut rows = vec![setting("Meine Belege lesen lassen", if on { "Die KI trägt Betrag, Datum und Kategorie ein" } else { "Betrag, Datum und Kategorie trägst du selbst ein" }, read, cx)];
            if !ai.problem.is_empty() {
                rows.push(setting("Die KI antwortet gerade nicht", ai.problem.clone(), icon("warning-circle").text_color(t.warn), cx).bg(t.warn_soft));
            }
            all.push(section("Belege", rows, cx));
        } else {
            all.push(section("Belege", vec![setting("Noch keine KI eingerichtet", if admin { "Ihre Adresse trägst du am Server ein" } else { "Dein Admin kann eine einrichten" }, div(), cx)], cx));
        }
        if admin {
            let pick = |job: Job, key: &'static str, name: &'static str, note: String, cx: &mut Context<Self>| {
                let now = chosen(ai, job);
                let text = if now.is_empty() { nothing_chosen(job).to_string() } else { now };
                setting(name, note, disabled(select(key, self.anchor(key), text, cx), self.settings.busy).on_click(cx.listener(move |this, _, w, cx| this.choose_model(job, key, w, cx))), cx)
            };
            let mut rows = vec![];
            if ai.there {
                let running = if ai.model.is_empty() || !chosen(ai, Job::Read).is_empty() { String::new() } else { format!("Zurzeit {}", ai.model) };
                rows.push(pick(Job::Read, "model-read", "Belege lesen", running, cx));
            }
            // an older server has one model for everything
            if ai.chosen.is_some() {
                if ai.there {
                    rows.push(pick(Job::Ask, "model-ask", "Fragen beantworten", String::new(), cx));
                }
                if self.state.dictation {
                    rows.push(pick(Job::Listen, "model-listen", "Diktate aufschreiben", String::new(), cx));
                }
            }
            if !rows.is_empty() {
                all.push(section("Modelle", rows, cx));
            }
        }
        if self.state.dictation {
            let speaks = LANGUAGES.iter().find(|l| l.0 == self.prefs.speaks).map_or(self.prefs.speaks.as_str(), |l| l.1).to_string();
            let microphone = if self.prefs.microphone.is_empty() { SYSTEM_MICROPHONE.to_string() } else { self.prefs.microphone.clone() };
            all.push(section("Diktieren", vec![
                setting("Gesprochene Sprache", "", select("speaks", self.anchor("speaks"), speaks, cx).on_click(cx.listener(|this, _, w, cx| this.choose_language(w, cx))), cx),
                setting("Mikrofon", "", select("microphone", self.anchor("microphone"), microphone, cx).on_click(cx.listener(|this, _, w, cx| this.choose_microphone(w, cx))), cx),
            ], cx));
        } else if admin {
            all.push(section("Diktieren", vec![setting("Noch nicht eingerichtet", "Die Adresse des Sprachmodells trägst du am Server ein", div(), cx)], cx));
        }
        all
    }

    fn part_storage(&self, cx: &mut Context<Self>) -> Vec<Section> {
        let t = cx.look().clone();
        let row = |name: &'static str, s: &Stored, cx: &App| fact(name, format!("{}, {}", many(s.receipts as usize, "Beleg", "Belege"), many(s.files as usize, "Datei", "Dateien")), format::size(s.bytes), cx);
        let mut rows = vec![];
        match &self.settings.account {
            Some(a) => {
                rows.push(row("Meine Belege auf dem Server", &a.own, cx));
                rows.extend(a.all.as_ref().map(|c| row("Ganze Firma auf dem Server", c, cx)));
            }
            None => rows.push(setting("Meine Belege auf dem Server", "", self.pending(cx), cx)),
        }
        let Some((here, free)) = &self.settings.room else {
            rows.push(setting("Auf diesem Computer", "", spinner(16., t.muted), cx));
            return vec![section("Belege und Dateien", rows, cx)];
        };
        rows.push(row("Auf diesem Computer", here, cx));
        if let Some(n) = self.state.policy.free_after {
            rows.push(fact("Freigeben, was ungeöffnet bleibt", "", format!("Nach {}", days(n)), cx));
        }
        // everybody else's devices do it by themselves, if the admins want that
        if free.bytes > 0 && self.state.me.admin {
            let b = disabled(button("free-room", Kind::Plain, cx), self.settings.busy).child(format!("{} freigeben", format::size(free.bytes))).on_click(cx.listener(|this, _, _, cx| this.free_room(cx)));
            rows.push(setting("Platz schaffen", "Was auf dem Server liegt, wird beim Öffnen wieder geladen", b, cx));
        }
        vec![section("Belege und Dateien", rows, cx)]
    }

    fn part_company(&self, cx: &mut Context<Self>) -> Vec<Section> {
        let s = &self.state;
        let active = s.people.iter().filter(|p| p.access == groschen_model::Access::Active).count();
        let open = |id: &'static str, cx: &App| button(id, Kind::Plain, cx).child("Öffnen");
        let people = vec![
            setting("Personen", many(active, "Person", "Personen"), open("to-people", cx).on_click(cx.listener(|this, _, w, cx| this.go(Page::People, w, cx))), cx),
            setting("Jemanden einladen", "Ein Code für eine Person, sieben Tage gültig", button("invite", Kind::Plain, cx).child("Einladen").on_click(cx.listener(|this, _, w, cx| this.open_invite(w, cx))), cx),
            setting("Firmencode", "Für mehrere auf einmal, du gibst sie danach frei", button("team-code", Kind::Plain, cx).child("Zeigen").on_click(cx.listener(|this, _, w, cx| this.show_team_code(w, cx))), cx),
        ];
        let l = &s.lists;
        let counts = [l.categories.iter().filter(|i| !i.retired).count(), l.cost_centers.iter().filter(|i| !i.retired).count(), l.projects.iter().filter(|i| !i.retired).count()];
        let mut lists: Vec<Div> = ["Kategorien", "Kostenstellen", "Kunden und Projekte"].into_iter().zip(counts).enumerate().map(|(i, (name, n))| {
            let b = button(("to-list", i), Kind::Plain, cx).child("Bearbeiten").on_click(cx.listener(move |this, _, w, cx| this.show_list(i, w, cx)));
            setting(name, n.to_string(), b, cx)
        }).collect();
        let money = |c| format::money(c, "EUR");
        let day = rates::find(&s.rates, "", self.today()).map(|f| format!("Deutschland: {} am Tag, {} bei An- und Abreise", money(f.rate.full), money(f.rate.part))).unwrap_or_default();
        lists.push(setting("Spesensätze", day, button("to-rates", Kind::Plain, cx).child("Bearbeiten").on_click(cx.listener(|this, _, w, cx| this.go(Page::Rates, w, cx))), cx));
        vec![section("Personen", people, cx), section("Listen", lists, cx), section("Löschen und Speicher", self.policy_rows(cx), cx)]
    }

    /// What everybody but the admins may do.
    fn policy_rows(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let (me, now) = (cx.entity(), self.state.policy);
        let set = move |change: &dyn Fn(&mut Policy), cx: &mut App| {
            me.update(cx, |this, cx| {
                let client = this.client.clone();
                // all three go together: what was changed just before must not be undone with this one
                let mut policy = client.state().policy;
                change(&mut policy);
                this.at_server("", async move {
                    client.admin(Admin::SetPolicy { policy }).await?;
                    client.sync().await
                }, cx);
            })
        };
        let at = |found: Option<usize>| found.unwrap_or(usize::MAX);
        let delete = segments("may-delete", &Deletable::ALL.map(Deletable::label), at(Deletable::ALL.iter().position(|d| *d == now.delete)), {
            let set = set.clone();
            move |i, _, cx| set(&|p| p.delete = Deletable::ALL[i], cx)
        }, cx);
        let free = segments("free-after", &FREE.map(|f| f.0), at(FREE.iter().position(|f| f.1 == now.free_after)), {
            let set = set.clone();
            move |i, _, cx| set(&|p| p.free_after = FREE[i].1, cx)
        }, cx);
        let clear = switch("may-delete-all", "Alles auf einmal löschen", now.delete_all, cx).when(self.settings.busy, |d| d.opacity(0.5)).on_click(move |_, _, cx| set(&|p| p.delete_all ^= true, cx));
        vec![
            setting("Eigene Belege und Reisen löschen", "Geprüftes bleibt immer, Admins dürfen den Rest löschen", delete, cx),
            setting("Alles auf einmal löschen", "Trennt auch alle Geräte der Person", clear, cx),
            setting("Platz auf Geräten freigeben", "Was so lange ungeöffnet blieb und auf dem Server liegt", free, cx),
        ]
    }

    fn part_keys(&self, cx: &mut Context<Self>) -> Vec<Section> {
        let row = |name: &'static str, all: &[String], cx: &App| setting(name, "", div().flex().gap(px(4.)).children(all.iter().map(|k| kbd(k.clone(), cx))), cx).min_h(px(42.)).py(px(5.));
        let one = |k: &str| [k.to_string()];
        let enter = if cfg!(target_os = "macos") { "↵" } else { "Enter" };
        let mut all = vec![
            section("Überall", vec![
                row("Suchen und Befehle", &[keys("K")], cx),
                row("Neuer Beleg", &[keys("N")], cx),
                row("Datei wählen", &[keys("O")], cx),
                row("Aus der Zwischenablage", &[keys("V")], cx),
                row("Diktieren", &[keys("D")], cx),
                row("In den Belegen suchen", &[keys("F")], cx),
                row("Rückgängig", &[keys("Z")], cx),
            ], cx),
            section("In der Liste", vec![
                row("Öffnen", &one(enter), cx),
                row("Mehrere auswählen", &["Umschalt ↑".to_string(), "↓".into()], cx),
                row("Alle auswählen", &[keys("A")], cx),
                row("Löschen", &one("Entf"), cx),
                row("Seite blättern", &["Alt Bild↑".to_string(), "Bild↓".into()], cx),
            ], cx),
        ];
        if self.state.me.admin {
            all.push(section("Beim Prüfen", vec![row("Geprüft", &one(enter), cx), row("Überspringen", &one("→"), cx), row("Rückfrage", &one("R"), cx), row("Ablehnen", &one("A"), cx)], cx));
        }
        all
    }

    fn part_about(&self, cx: &mut Context<Self>) -> Vec<Section> {
        let t = cx.look().clone();
        let installed = crate::update::is_installed();
        let look = |cx: &mut Context<Self>| button("update-look", Kind::Plain, cx).child("Nach Updates suchen").on_click(cx.listener(|this, _, w, cx| this.look_for_update(w, cx))).into_any_element();
        let busy = |text: String| div().flex().items_center().gap(px(8.)).text_color(t.muted).child(spinner(16., t.muted)).child(text).into_any_element();
        let control = match &self.update {
            Update::Looking => Some(busy("Sucht".into())),
            Update::Loading(v) => Some(busy(format!("Lädt {v}"))),
            Update::Ready(o, _) => Some(button("update-now", Kind::Primary, cx).child(format!("Auf {} aktualisieren", o.version)).tip("Groschen startet dafür kurz neu").on_click(cx.listener(|this, _, w, cx| this.install_update(w, cx))).into_any_element()),
            Update::Failed(_) | Update::None if installed => Some(look(cx)),
            _ => None,
        };
        let problem = if let Update::Failed(e) = &self.update { Some(div().small().text_color(t.warn).child(e.clone())) } else { None };
        let system = if cfg!(target_os = "macos") { "macOS" } else { "Windows" };
        let plate = panel(cx)
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(16.))
            .p(px(20.))
            .child(img("app/icon-about.svg").size(px(56.)).flex_shrink_0())
            .child(div().flex_1().min_w(px(150.)).child(div().headline().child("Groschen")).child(div().digits().text_color(t.muted).child(format!("Version {} für {system}", env!("CARGO_PKG_VERSION")))).children(problem))
            .children(control);
        let mut all = vec![bare("", plate)];
        if installed {
            all.push(section("Updates", vec![setting("Von selbst suchen", "", switch("auto-update", "Von selbst suchen", self.prefs.auto_update, cx).on_click(cx.listener(|this, _, _, cx| this.prefer(|p| p.auto_update ^= true, cx))), cx)], cx));
        }
        let doc = |name: &str| format!("{PROJECT}/blob/main/docs/{name}.de.md");
        all.push(section("Mehr", vec![
            link("guide", "Anleitung", "", doc("GUIDE"), cx),
            link("privacy", "Datenschutz", "", doc("PRIVACY"), cx),
            link("issues", "Fehler melden", "", format!("{PROJECT}/issues"), cx),
            link("source", "Quelltext und Lizenzen", "MIT, Schriften unter OFL, Icons von Phosphor", PROJECT.into(), cx),
        ], cx));
        all
    }
}

const SYSTEM_MICROPHONE: &str = "Wie im System";

/// Empty = no choice was made.
fn chosen(ai: &AiState, job: Job) -> String {
    match (&ai.chosen, job) {
        (Some(c), Job::Read) => c.read.clone(),
        (Some(c), Job::Ask) => c.ask.clone(),
        (Some(c), Job::Listen) => c.listen.clone(),
        // an older server only says which one it uses
        (None, _) => ai.model.clone(),
    }
}

fn nothing_chosen(job: Job) -> &'static str {
    if job == Job::Ask { "Wie beim Lesen" } else { "Automatisch" }
}

/// For the test that everything which can be found is there.
#[cfg(test)]
impl Desk {
    pub fn lost_hits(&mut self, cx: &mut Context<Self>) -> Vec<&'static str> {
        let admin = self.state.me.admin;
        HITS.iter().filter(|h| admin || !h.admin).filter(|h| {
            self.settings.part = h.part;
            !self.part_sections(600., cx).iter().any(|s| s.title == h.section)
        }).map(|h| h.name).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn times_are_told_as_people_do() {
        assert_eq!([10, 60, 7200].map(|s| ago(1_000_000 - s, 1_000_000)), ["Gerade eben", "Vor 1 Minute", "Vor 2 Stunden"]);
    }

    #[::core::prelude::v1::test]
    fn only_admins_see_the_company() {
        let has = |admin| Part::groups(admin).iter().any(|g| g.1.contains(&Part::Company));
        assert!(has(true) && !has(false));
    }

    #[::core::prelude::v1::test]
    fn the_search_finds_by_other_words_and_keeps_to_what_one_may() {
        assert_eq!(hits("dunkel", false)[0].name, "Farbschema");
        assert_eq!(hits("Mod", true)[0].name, "Modell zum Lesen");
        assert!(hits("modell", false).iter().all(|h| !h.admin) && hits("  ", true).is_empty() && hits("xyz", true).is_empty());
    }
}
