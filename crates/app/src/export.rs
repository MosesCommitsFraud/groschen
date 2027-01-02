//! "Zusammenstellen": receipts and trips as a PDF, a ZIP or a sheet for Excel.

use crate::compose::Leave;
use crate::desk::Desk;
use crate::dialog::backdrop;
use crate::list::{Period, Place};
use crate::theme::{EDGE, Look as _, Type as _};
use crate::trips::labelled;
use crate::ui::*;
use chrono::{Months, NaiveDate};
use futures::StreamExt as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_export::{Kind as Form, Progress, Report, Selection};
use groschen_model::overview::{Filter, day_of};
use groschen_model::{Receipt, Trip, format};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Export {
    receipts: Vec<String>,
    trips: Vec<String>,
    form: usize,
    title: Entity<InputState>,
    period: Entity<InputState>,
    stage: Stage,
    stop: Arc<AtomicBool>,
    /// Of the dialog itself, for the time without fields.
    focus: FocusHandle,
    back: Option<FocusHandle>,
    _subs: [Subscription; 2],
}

enum Stage {
    Asking,
    Writing(Progress),
    /// What is to be opened then, what it says, and how it went.
    Done(PathBuf, String, Report),
}

/// A name nothing has yet in this folder: nobody was asked whether something may be replaced.
fn free(dir: &std::path::Path, name: &str) -> PathBuf {
    let (stem, end) = name.rsplit_once('.').unwrap_or((name, ""));
    let names = std::iter::once(name.to_string()).chain((2..).map(|n| format!("{stem} ({n}).{end}")));
    names.map(|n| dir.join(n)).find(|p| !p.exists()).unwrap_or_else(|| dir.join(name))
}

/// "Januar 2027", or the first and the last day.
fn span(days: impl Iterator<Item = NaiveDate> + Clone) -> String {
    let (Some(a), Some(b)) = (days.clone().min(), days.max()) else { return String::new() };
    if format::month(a) == format::month(b) { format::month(a) } else { format!("{} – {}", format::date(a), format::date(b)) }
}

/// The trips that belong to a list of receipts: those the receipts are from. A trip may also consist of nothing but
/// its allowance, so as long as the list shows everything of a time or person, those go with it too.
fn trips_for(all: &[Trip], receipts: &[&Receipt], whole: Option<&Filter>) -> Vec<String> {
    let used: BTreeSet<&str> = receipts.iter().map(|r| r.fields.trip.as_str()).collect();
    let plain = whole.filter(|f| f.search.trim().is_empty() && f.category.is_none() && f.project.is_none() && f.cost_center.is_none() && f.trip.is_none() && !f.attention);
    all.iter()
        .filter(|t| t.deleted.is_none())
        .filter(|t| {
            let end = t.end.date();
            used.contains(t.id.as_str()) || plain.is_some_and(|f| f.person.as_ref().is_none_or(|p| *p == t.person) && f.status.is_none_or(|s| s == t.status) && f.from.is_none_or(|d| end >= d) && f.until.is_none_or(|d| end <= d))
        })
        .map(|t| t.id.clone())
        .collect()
}

impl Desk {
    /// What is chosen in the list, or else all of it.
    pub fn export_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_all(window, cx);
        let some = !self.list.picked.is_empty();
        let ids = if some { self.chosen_receipts() } else { self.listed() };
        let receipts: Vec<&Receipt> = ids.iter().filter_map(|i| self.state.receipt(i)).collect();
        // trips without receipts are only there where receipts are not chosen by what has to be done with them
        let filter = match &self.list.place {
            Place::All => Some(self.list.filter.clone()),
            Place::Trip(t) => Some(Filter { trip: Some(t.clone()), ..self.list.filter.clone() }),
            Place::Person(p) => Some(Filter { person: Some(p.clone()), ..self.list.filter.clone() }),
            _ => None,
        };
        let trips = trips_for(&self.state.trips, &receipts, filter.as_ref().filter(|_| !some));
        let period = if some || self.list.period == Period::All { span(receipts.iter().map(|r| day_of(r))) } else { self.list.period.label(self.today()) };
        if ids.is_empty() && trips.is_empty() {
            return self.say("Hier gibt es nichts zusammenzustellen.", cx);
        }
        self.ask_export(ids, trips, String::new(), period, window, cx);
    }

    pub fn export_trip(&mut self, t: &Trip, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.state.receipts.iter().filter(|r| r.fields.trip == t.id).map(|r| r.id.clone()).collect();
        let period = span([t.start.date(), t.end.date()].into_iter());
        self.ask_export(ids, vec![t.id.clone()], t.title.clone(), period, window, cx);
    }

    /// Everything of a month, as it goes to the books.
    pub fn month_selection(&self, month: NaiveDate) -> Selection {
        let (ids, trips) = self.of_month(month);
        let s = &self.state;
        Selection {
            receipts: ids.iter().filter_map(|i| s.receipt(i)).cloned().collect(),
            trips: trips.iter().filter_map(|i| s.trip(i)).cloned().collect(),
            lists: s.lists.clone(),
            people: s.people.clone(),
            rates: s.rates.clone(),
            title: String::new(),
            period: format::month(month),
            company: s.company.clone(),
        }
    }

    fn of_month(&self, month: NaiveDate) -> (Vec<String>, Vec<String>) {
        let filter = Filter { from: Some(month), until: (month + Months::new(1)).pred_opt(), ..Default::default() };
        let receipts: Vec<&Receipt> = self.state.receipts.iter().filter(|r| filter.fits(r, &self.state.lists, "")).collect();
        (receipts.iter().map(|r| r.id.clone()).collect(), trips_for(&self.state.trips, &receipts, Some(&filter)))
    }

    /// PDF and Excel of a month, into a folder that is asked for.
    pub fn export_month(&mut self, month: NaiveDate, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Hier speichern".into()) });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(dirs))) = asked.await else { return };
            let Some(dir) = dirs.into_iter().next() else { return };
            this.update_in(cx, |this, w, cx| this.write_month(month, dir, w, cx)).ok();
        })
        .detach();
    }

    pub fn write_month(&mut self, month: NaiveDate, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.month_selection(month);
        let files = [Form::Pdf, Form::Excel].map(|f| (f, free(&dir, &groschen_export::file_name(f, &selection)))).to_vec();
        let (ids, trips) = self.of_month(month);
        self.ask_export(ids, trips, String::new(), format::month(month), window, cx);
        if let Some(e) = self.export.as_mut() {
            e.stage = Stage::Writing(Progress { done: 0, total: selection.receipts.len() });
            window.focus(&e.focus, cx);
        }
        self.write_files(files, dir, "PDF und Excel sind gespeichert.".into(), selection, window, cx);
    }

    #[cfg(test)]
    pub fn is_written(&self) -> bool {
        matches!(self.export.as_ref().map(|e| &e.stage), Some(Stage::Done(..)))
    }

    fn ask_export(&mut self, receipts: Vec<String>, trips: Vec<String>, title: String, period: String, window: &mut Window, cx: &mut Context<Self>) {
        let back = window.focused(cx);
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("Spesenabrechnung").default_value(title));
        let period = cx.new(|cx| InputState::new(window, cx).default_value(period));
        let subs = [&title, &period].map(|i| {
            cx.subscribe_in(i, window, |this, _, e: &InputEvent, w, cx| match e {
                InputEvent::PressEnter { .. } => this.write_export(w, cx),
                _ => cx.notify(),
            })
        });
        title.update(cx, |t, cx| t.focus(window, cx));
        self.export = Some(Export { receipts, trips, form: self.prefs.export.min(Form::ALL.len() - 1), title, period, stage: Stage::Asking, stop: Default::default(), focus: cx.focus_handle(), back, _subs: subs });
        cx.notify();
    }

    pub fn leave_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = self.export.take() {
            e.stop.store(true, Ordering::Relaxed);
            window.focus(&e.back.unwrap_or(self.focus.clone()), cx);
            cx.notify();
        }
    }

    fn selection(&self, e: &Export, cx: &App) -> Selection {
        let s = &self.state;
        Selection {
            receipts: e.receipts.iter().filter_map(|i| s.receipt(i)).cloned().collect(),
            trips: e.trips.iter().filter_map(|i| s.trip(i)).cloned().collect(),
            lists: s.lists.clone(),
            // a person who is no admin gets no list of people
            people: if s.people.iter().any(|p| p.id == s.me.id) { s.people.clone() } else { s.people.iter().cloned().chain([s.me.clone()]).collect() },
            rates: s.rates.clone(),
            title: e.title.read(cx).value().trim().into(),
            period: e.period.read(cx).value().trim().into(),
            company: s.company.clone(),
        }
    }

    fn write_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.export.as_ref().filter(|e| matches!(e.stage, Stage::Asking)) else { return };
        let form = Form::ALL[e.form];
        let selection = self.selection(e, cx);
        let dir = self.prefs.export_dir.clone().filter(|d| d.is_dir()).or_else(dirs::document_dir).or_else(dirs::home_dir).unwrap_or_default();
        let asked = cx.prompt_for_new_path(&dir, Some(&groschen_export::file_name(form, &selection)));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut path))) = asked.await else { return };
            if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case(form.extension())) {
                let mut name = path.file_name().unwrap_or_default().to_os_string();
                name.push(format!(".{}", form.extension()));
                path.set_file_name(name);
            }
            let text = format!("„{}“ ist gespeichert.", path.file_name().unwrap_or_default().to_string_lossy());
            this.update_in(cx, |this, w, cx| this.write_files(vec![(form, path.clone())], path, text, selection, w, cx)).ok();
        })
        .detach();
    }

    /// Writes one file after the other. The dialog shows how far it is.
    fn write_files(&mut self, files: Vec<(Form, PathBuf)>, open: PathBuf, text: String, selection: Selection, window: &mut Window, cx: &mut Context<Self>) {
        let Some(stop) = self.export.as_ref().map(|e| e.stop.clone()) else { return };
        let client = self.client.clone();
        let dir = files.first().and_then(|(_, p)| p.parent()).map(PathBuf::from);
        cx.spawn_in(window, async move |this, cx| {
            let (tx, mut steps) = futures::channel::mpsc::unbounded();
            let mine = stop.clone();
            let work = cx.background_spawn(async move {
                let load = |id: &str| {
                    let file = futures::executor::block_on(client.file(id)).map_err(|e| e.to_string())?;
                    std::fs::read(file).map_err(|e| e.to_string())
                };
                let mut all = Report::default();
                for (form, to) in files {
                    let r = groschen_export::export_to(form, &selection, &load, &to, &mut |p| {
                        tx.unbounded_send(p).ok();
                        !mine.load(Ordering::Relaxed)
                    })?;
                    all.receipts = r.receipts;
                    all.missing.extend(r.missing.into_iter().filter(|m| !all.missing.contains(m)).collect::<Vec<_>>());
                }
                Ok::<_, groschen_export::ExportError>(all)
            });
            this.update_in(cx, |this, w, cx| {
                if let Some(e) = this.export.as_ref() {
                    w.focus(&e.focus, cx);
                }
            })
            .ok();
            while let Some(p) = steps.next().await {
                this.update(cx, |this, cx| {
                    if let Some(e) = this.export.as_mut().filter(|e| Arc::ptr_eq(&e.stop, &stop)) {
                        e.stage = Stage::Writing(p);
                        cx.notify();
                    }
                })
                .ok();
            }
            let done = work.await;
            this.update(cx, |this, cx| {
                let Some(e) = this.export.as_mut().filter(|e| Arc::ptr_eq(&e.stop, &stop)) else { return };
                match done {
                    Ok(report) => {
                        this.prefs.export_dir = dir;
                        this.prefs.save();
                        e.stage = Stage::Done(open, text, report);
                    }
                    Err(why) => {
                        e.stage = Stage::Asking;
                        this.say(why.to_string(), cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn render_export(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let e = self.export.as_ref()?;
        let t = cx.look().clone();
        let wide = f32::from(window.viewport_size().width);
        let n = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
        let input = |id: &'static str, label: &'static str, s: &Entity<InputState>, cx: &App| {
            let on = s.read(cx).focus_handle(cx).is_focused(window);
            labelled(label, box_shell(id, on, cx).child(div().flex_1().min_w_0().child(input(s).appearance(false).px_0().body().aria_label(label))), cx)
        };
        let foot = || div().flex().items_center().justify_end().gap(px(8.)).pt(px(8.));
        let quit = |text: &'static str, cx: &mut Context<Self>| button("export-leave", Kind::Quiet, cx).child(text).on_click(cx.listener(|this, _, w, cx| this.leave_export(w, cx)));
        let body = match &e.stage {
            Stage::Asking => {
                let me = cx.entity();
                let selection = self.selection(e, cx);
                let open = selection.receipts.iter().filter(|r| !r.status.is_closed()).count();
                // the same words and numbers as in the overview of the PDF
                let sum = groschen_export::total(&selection);
                let line = |what: String, cents| div().flex().items_baseline().child(div().flex_1().text_color(t.muted).child(what)).child(div().digits().child(format::money(cents, "EUR")));
                let sums = div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .pt(px(6.))
                    .pb(px(10.))
                    .child(line(n(selection.receipts.len(), "Beleg", "Belege"), sum.receipts.euro))
                    .when(sum.by_company != 0, |d| d.child(line("davon Firma bezahlt".into(), sum.by_company)))
                    .when(!selection.trips.is_empty(), |d| d.child(line(format!("Pauschalen für {}", n(selection.trips.len(), "Reise", "Reisen")), sum.allowance)))
                    .child(div().flex().items_baseline().strong().child(div().flex_1().child("Erstattung")).child(div().digits().child(format::money(sum.refund, "EUR"))));
                let forms = segments("export-form", &if wide < 540. { ["PDF", "ZIP", "Excel"] } else { Form::ALL.map(Form::label) }, e.form, move |i, _, cx| me.update(cx, |this, cx| {
                    if let Some(e) = this.export.as_mut() {
                        e.form = i;
                    }
                    this.prefs.export = i;
                    this.prefs.save();
                    cx.notify();
                }), cx);
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(sums)
                    .child(labelled("Datei", div().flex().child(forms), cx))
                    .child(input("export-title", "Titel", &e.title, cx))
                    .child(input("export-period", "Zeitraum", &e.period, cx))
                    .when(self.state.me.admin && open > 0, |d| d.child(div().pt(px(4.)).flex().items_center().gap(px(7.)).text_color(t.muted).child(dot(t.warn)).child(format!("{} noch nicht geprüft", if open == 1 { "Ein Beleg ist".to_string() } else { format!("{open} Belege sind") }))))
                    .child(foot().child(quit("Abbrechen", cx)).child(button("export-save", Kind::Primary, cx).child("Speichern").on_click(cx.listener(|this, _, w, cx| this.write_export(w, cx)))))
            }
            Stage::Writing(p) => div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(div().text_color(t.muted).digits().child(format!("{} von {}", p.done, p.total)))
                .child(div().h(px(3.)).w_full().rounded(px(2.)).bg(t.line_strong).child(div().h_full().rounded(px(2.)).bg(t.accent).w(relative(p.done as f32 / p.total.max(1) as f32))))
                .child(foot().child(quit("Abbrechen", cx))),
            Stage::Done(path, text, report) => {
                let to = path.clone();
                let missing = report.missing.len();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().child(text.clone()))
                    .when(missing > 0, |d| {
                        d.child(div().flex().gap(px(7.)).items_center().text_color(t.warn).child(dot(t.warn)).child(if missing == 1 { "Eine Datei fehlt darin:".to_string() } else { format!("{missing} Dateien fehlen darin:") }))
                            .child(div().text_color(t.muted).children(report.missing.iter().take(6).cloned().map(|m| div().truncate().child(m))).when(missing > 6, |d| d.child(format!("und {} weitere", missing - 6))))
                    })
                    .child(foot().child(quit("Fertig", cx)).child(button("export-open", Kind::Primary, cx).child("Öffnen").on_click(cx.listener(move |this, _, w, cx| {
                        cx.open_with_system(&to);
                        this.leave_export(w, cx);
                    }))))
            }
        };
        Some(
            deferred(
                backdrop("export-back", cx).child(
                    floating(cx)
                        .id("export")
                        .track_focus(&e.focus)
                        .occlude()
                        .w(px(520f32.min(wide - 32.)))
                        .p(px(EDGE))
                        .gap(px(6.))
                        .key_context("Dialog")
                        .on_action(cx.listener(|this, _: &Leave, w, cx| this.leave_export(w, cx)))
                        .child(div().title().child("Zusammenstellen"))
                        .child(body),
                ),
            )
            .with_priority(3),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use groschen_model::{Fields, Status};

    #[::core::prelude::v1::test]
    fn trips_without_receipts_are_not_forgotten() {
        let trip = |id: &str, person: &str, end: &str| Trip { id: id.into(), person: person.into(), end: format!("{end}T18:00:00").parse().unwrap(), status: Status::Open, ..Default::default() };
        let all = [trip("a", "anna", "2027-01-14"), trip("b", "ben", "2027-01-20"), trip("c", "anna", "2026-11-02")];
        let r = Receipt { fields: Fields { trip: "b".into(), ..Default::default() }, ..Default::default() };
        assert_eq!(trips_for(&all, &[&r], None), ["b"]);
        let january = Filter { from: "2027-01-01".parse().ok(), until: "2027-01-31".parse().ok(), ..Default::default() };
        assert_eq!(trips_for(&all, &[], Some(&january)), ["a", "b"]);
        assert_eq!(trips_for(&all, &[], Some(&Filter { person: Some("anna".into()), ..january.clone() })), ["a"]);
        assert!(trips_for(&all, &[], Some(&Filter { category: Some("taxi".into()), ..january })).is_empty());
        assert_eq!(span(["2027-01-03", "2027-01-20"].map(|d| d.parse().unwrap()).into_iter()), "Januar 2027");
        assert_eq!(span(["2027-02-03", "2026-12-20"].map(|d| d.parse().unwrap()).into_iter()), "20.12.2026 – 03.02.2027");
    }
}
