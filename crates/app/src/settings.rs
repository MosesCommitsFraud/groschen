//! The settings: how the app looks and behaves here, one's own access and devices, the AI, storage, and for admins the
//! company. Their parts stand in the bar on the left.

use crate::desk::{Desk, Page};
use crate::people::device_row;
use crate::shell::{entry, glyph, label};
use crate::theme::{Choice, EDGE, Look as _, Type as _};
use crate::ui::*;
use crate::update::Update;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::link::proto::{Account, Admin, AiState, Device, Stored};
use groschen_model::{Deletable, Policy, format, rates};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    General,
    Access,
    Devices,
    Usage,
    Ai,
    Storage,
    Company,
    Keys,
    About,
}

impl Part {
    const PERSON: [Part; 3] = [Part::General, Part::Access, Part::Devices];
    const RECEIPTS: [Part; 3] = [Part::Usage, Part::Ai, Part::Storage];
    const APP: [Part; 2] = [Part::Keys, Part::About];

    /// In their groups, as they stand on the left.
    pub fn groups(admin: bool) -> Vec<(&'static str, Vec<Part>)> {
        let mut g = vec![("Persönlich", Self::PERSON.to_vec()), ("Belege", Self::RECEIPTS.to_vec())];
        if admin {
            g.push(("Firma", vec![Part::Company]));
        }
        g.push(("App", Self::APP.to_vec()));
        g
    }

    pub fn name(self) -> &'static str {
        match self {
            Part::General => "Allgemein",
            Part::Access => "Zugang",
            Part::Devices => "Geräte",
            Part::Usage => "Nutzung",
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
            Part::Usage => "chart-bar",
            Part::Ai => "cpu",
            Part::Storage => "hard-drives",
            Part::Company => "buildings",
            Part::Keys => "keyboard",
            Part::About => "info",
        }
    }
}

#[derive(Default)]
pub struct Settings {
    pub part: Part,
    /// Where one came from.
    pub back: Page,
    devices: Option<Vec<Device>>,
    account: Option<Account>,
    ai: Option<AiState>,
    /// Whether data goes directly or over a relay.
    direct: Option<bool>,
    /// What the files here take, and how much of it can be fetched again.
    room: Option<(Stored, Stored)>,
    /// Why the server did not say.
    problem: Option<String>,
    /// Something is being changed at the server.
    busy: bool,
    pub usage: crate::usage::Usage,
}

const THEMES: [Choice; 3] = [Choice::System, Choice::Light, Choice::Dark];
/// After how long devices let go of what the server has.
const FREE: [(&str, Option<u16>); 4] = [("Nie", None), ("7 Tage", Some(7)), ("30 Tage", Some(30)), ("90 Tage", Some(90))];
const PROJECT: &str = "https://github.com/MosesCommitsFraud/groschen";
/// The widest a part gets; the one with the chart gets more.
const COLUMN: f32 = 860.;
const WIDE: f32 = 1200.;

/// What is set on the left, in a few words what it means where the name does not say it, and on the right the control.
fn setting(name: impl Into<SharedString>, note: impl Into<SharedString>, control: impl IntoElement, cx: &App) -> Div {
    let (name, note) = (name.into(), note.into());
    div()
        .flex()
        .items_center()
        .gap(px(24.))
        .min_h(px(52.))
        .px(px(16.))
        .py(px(9.))
        .child(div().flex_1().min_w_0().child(name).when(!note.is_empty(), |d| d.child(div().small().text_color(cx.look().muted).child(note))))
        .child(div().flex().flex_shrink_0().max_w(relative(0.62)).items_center().gap(px(8.)).child(control))
}

/// With a wide switch, which goes below the words where there is no room beside them.
fn setting_or_below(name: &'static str, note: &'static str, control: impl IntoElement, cx: &App) -> Div {
    let words = div().flex_1().flex_basis(px(240.)).min_w_0().child(name).child(div().small().text_color(cx.look().muted).child(note));
    div().flex().flex_wrap().items_center().gap_x(px(24.)).gap_y(px(10.)).min_h(px(52.)).px(px(16.)).py(px(9.)).child(words).child(div().flex_shrink_0().child(control))
}

/// Something that can only be read.
fn fact(name: impl Into<SharedString>, value: impl Into<SharedString>, cx: &App) -> Div {
    setting(name, "", div().min_w_0().truncate().digits().text_color(cx.look().mid).child(value.into()), cx)
}

fn section(title: &'static str, rows: Vec<Div>, cx: &App) -> Div {
    div().flex().flex_col().gap(px(10.)).when(!title.is_empty(), |d| d.child(div().strong().child(title))).child(card(rows, cx))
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
    /// The model that answers, once: the chat says who it talks to.
    pub fn load_model(&mut self, cx: &mut Context<Self>) {
        if self.settings.ai.is_some() {
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            // without an answer there is just no name
            if let Ok(a) = client.ai_state().await {
                this.update(cx, |this, cx| {
                    this.settings.ai = Some(a);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn model(&self) -> Option<&str> {
        self.settings.ai.as_ref().map(|a| a.model.as_str()).filter(|m| !m.is_empty())
    }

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
            let (devices, account, ai, direct) = futures::join!(client.devices(), client.account(), client.ai_state(), client.is_direct());
            this.update(cx, |this, cx| {
                let s = &mut this.settings;
                s.direct = direct;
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

    pub fn show_part(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Settings {
            self.go(Page::Settings, window, cx);
        }
        self.settings.part = part;
        cx.notify();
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

    fn choose_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ai) = self.settings.ai.clone() else { return };
        let choices = ai.models.iter().map(|m| crate::popup::Choice::new(m.clone(), m.clone())).collect();
        self.choose("model", choices, &ai.model, false, |this, v, _, cx| {
            let (client, model) = (this.client.clone(), v.to_string());
            this.at_server("", async move { client.admin(Admin::SetModel { model }).await }, cx);
        }, window, cx);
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
    fn prefer(&mut self, f: impl FnOnce(&mut crate::prefs::Prefs), cx: &mut Context<Self>) {
        f(&mut self.prefs);
        self.prefs.save();
        self.prefs.apply_motion(cx);
        cx.notify();
    }

    // ---- drawing

    /// The parts in the bar on the left, in place of the pages.
    pub fn settings_entries(&self, folded: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.look().clone();
        let tip = |s: &str| folded.then(|| s.to_string());
        let back = self.settings.back;
        let mut rows = vec![entry("back", false, tip("Zurück"), cx).child(glyph("arrow-left", t.muted)).child(label("Zurück")).child(kbd("Esc", cx)).on_click(cx.listener(move |this, _, w, cx| this.go(back, w, cx))).into_any_element()];
        for (name, parts) in Part::groups(self.state.me.admin) {
            rows.push(if folded { div().h(px(17.)).flex_shrink_0().flex().flex_col().justify_center().child(rule(cx)).into_any_element() } else { div().flex_shrink_0().px(px(8.)).pt(px(16.)).pb(px(5.)).small().text_color(t.muted).child(name).into_any_element() });
            for p in parts {
                let on = self.settings.part == p;
                rows.push(entry(p.name(), on, tip(p.name()), cx).child(glyph(p.icon(), if on { t.accent } else { t.muted })).child(label(p.name())).on_click(cx.listener(move |this, _, w, cx| this.show_part(p, w, cx))).into_any_element());
            }
        }
        rows
    }

    /// The same as a menu, in a window without that bar.
    fn open_parts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let parts: Vec<Part> = Part::groups(self.state.me.admin).into_iter().flat_map(|g| g.1).collect();
        let c = parts.iter().map(|p| crate::popup::Choice::new(p.name(), p.name()).icon(p.icon())).collect();
        self.choose("part", c, self.settings.part.name(), false, move |this, v, w, cx| {
            if let Some(p) = parts.iter().find(|p| p.name() == v) {
                this.show_part(*p, w, cx);
            }
        }, window, cx);
    }

    pub fn render_settings(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let part = self.settings.part;
        let widest = if part == Part::Usage { WIDE } else { COLUMN };
        let width = (self.width(window) - 2. * EDGE).min(widest);
        let name = if self.side_w > 0. {
            div().headline().child(part.name()).into_any_element()
        } else {
            button("part", Kind::Quiet, cx).relative().ml(px(-8.)).px(px(8.)).text_color(t.ink).headline().child(self.anchor("part")).child(part.name()).child(icon("caret-down").size(px(14.)).text_color(t.muted)).on_click(cx.listener(|this, _, w, cx| this.open_parts(w, cx))).into_any_element()
        };
        let body = match part {
            Part::General => self.part_general(cx),
            Part::Access => self.part_access(cx),
            Part::Devices => self.part_devices(cx),
            Part::Usage => self.part_usage(width, cx),
            Part::Ai => self.part_ai(cx),
            Part::Storage => self.part_storage(cx),
            Part::Company => self.part_company(cx),
            Part::Keys => self.part_keys(cx),
            Part::About => self.part_about(cx),
        };
        let head = div().flex().flex_wrap().items_center().gap(px(8.)).min_h(px(40.)).child(div().flex().flex_1().child(name)).when(part == Part::Usage, |d| d.child(self.usage_choices(cx)));
        div().flex().flex_col().flex_1().min_h_0().w_full().child(
            div().id(part.name()).flex_1().min_h_0().w_full().overflow_y_scroll().flex().flex_col().items_center().child(div().flex().flex_col().flex_shrink_0().gap(px(28.)).w(px(width)).pt(px(if self.side_w > 0. { 8. } else { 16. })).pb(px(48.)).child(head).children(body)),
        )
    }

    fn part_general(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let t = cx.look().clone();
        let me = cx.entity();
        let theme = THEMES.iter().position(|c| *c == self.prefs.theme).unwrap_or(0);
        let themes = segments("theme", &["System", "Hell", "Dunkel"], theme, {
            let me = me.clone();
            move |i, w, cx| me.update(cx, |this, cx| this.set_theme(THEMES[i], w, cx))
        }, cx);
        let start = segments("start", &["Übersicht", "Belege"], self.prefs.start_receipts as usize, {
            let me = me.clone();
            move |i, _, cx| me.update(cx, |this, cx| this.prefer(|p| p.start_receipts = i == 1, cx))
        }, cx);
        let form = segments("form", &["PDF", "ZIP", "Excel"], self.prefs.export.min(2), move |i, _, cx| me.update(cx, |this, cx| this.prefer(|p| p.export = i, cx)), cx);
        let folder = self.prefs.export_dir.as_ref().map_or("Dokumente".to_string(), |d| d.file_name().map_or(d.display().to_string(), |n| n.to_string_lossy().into_owned()));
        let whole = self.prefs.export_dir.as_ref().map(|d| d.display().to_string());
        let folder = button("export-dir", Kind::Plain, cx).max_w(px(260.)).child(icon("folder-simple").size(px(15.)).text_color(t.muted)).child(div().min_w_0().truncate().child(folder)).when_some(whole, |b, w| b.tip(w)).on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx)));
        let mut all = vec![
            section("Darstellung", vec![
                setting("Farben", "", themes, cx),
                setting("Animationen", "", switch("motion", "Animationen", !self.prefs.still, cx).on_click(cx.listener(|this, _, _, cx| this.prefer(|p| p.still ^= true, cx))), cx),
                setting("Beim Start zeigen", "", start, cx),
            ], cx),
            section("Zusammenstellen", vec![setting("Format", "", form, cx), setting("Ordner", "", folder, cx)], cx),
        ];
        if self.state.me.admin {
            let hello = if cfg!(target_os = "macos") { "Einmal in der Woche mit Touch ID bestätigen" } else { "Einmal in der Woche mit Windows Hello bestätigen" };
            all.insert(1, section("Prüfen", vec![
                setting("Nächsten Beleg öffnen", "Sobald einer geprüft ist", switch("go-on", "Nächsten Beleg öffnen", self.prefs.go_on, cx).on_click(cx.listener(|this, _, _, cx| this.prefer(|p| p.go_on ^= true, cx))), cx),
                setting("Belege aller schützen", hello, switch("confirm-all", "Belege aller schützen", self.prefs.confirm_all, cx).on_click(cx.listener(|this, _, w, cx| this.toggle_confirm(w, cx))), cx),
            ], cx));
        }
        all
    }

    fn part_access(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let me = &self.state.me;
        let mut rows = vec![];
        if !self.state.company.is_empty() {
            rows.push(fact("Firma", self.state.company.clone(), cx));
        }
        rows.push(fact("Name", me.name.clone(), cx));
        rows.push(fact("Rolle", if me.admin { "Admin" } else { "Mitarbeit" }, cx));
        if let Some(c) = self.state.lists.cost_center(&me.cost_center) {
            rows.push(fact("Kostenstelle", c, cx));
        }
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
            section("", rows, cx),
            section("Wiederherstellung", vec![setting("Wiederherstellungsschlüssel", note, keys, cx)], cx),
            section("Abmelden", out, cx),
        ]
    }

    /// In place of what only the server knows.
    fn pending(&self, cx: &App) -> AnyElement {
        let t = cx.look();
        if self.settings.problem.is_some() { div().text_color(t.muted).child("Nicht erreichbar").into_any_element() } else { spinner(16., t.muted).into_any_element() }
    }

    fn part_devices(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let t = cx.look().clone();
        let (s, now) = (&self.state, self.now());
        let demo = self.client.is_demo();
        let mut rows = vec![setting("Server", "", div().flex().items_center().gap(px(8.)).text_color(t.mid).child(dot(if s.online { t.coin() } else { t.warn })).child(if s.online { "Verbunden" } else { "Nicht erreichbar" }), cx)];
        if let Some(d) = self.settings.direct {
            rows.push(fact("Verbindung", if d { "Direkt" } else { "Über ein Relay" }, cx));
        }
        let synced = if demo { "Gerade eben".to_string() } else { s.synced.map_or("Noch nicht".into(), |at| ago(at, now)) };
        let again = disabled(button("sync", Kind::Plain, cx), self.settings.busy || s.syncing).child("Jetzt abgleichen").on_click(cx.listener(|this, _, _, cx| {
            let client = this.client.clone();
            this.at_server("", async move { client.sync().await }, cx);
        }));
        rows.push(setting("Zuletzt abgeglichen", "", div().flex().items_center().gap(px(12.)).child(div().text_color(t.mid).child(synced)).child(again), cx));
        if !s.unsent.is_empty() {
            rows.push(fact("Noch zu senden", many(s.unsent.len(), "Änderung", "Änderungen"), cx));
        }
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
        vec![section("", rows, cx), div().flex().flex_col().gap(px(10.)).child(div().flex().items_center().child(div().flex_1().strong().child("Meine Geräte")).child(add)).child(list)]
    }

    fn part_ai(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let t = cx.look().clone();
        let Some(ai) = &self.settings.ai else {
            return vec![section("", vec![setting("KI am Server", "", self.pending(cx), cx)], cx)];
        };
        let state = |text: &'static str, good: bool| div().flex().items_center().gap(px(8.)).text_color(t.mid).child(dot(if good { t.coin() } else { t.warn })).child(text);
        if !ai.there {
            let note = if self.state.me.admin { "Adresse und Schlüssel trägst du am Server ein" } else { "Dein Admin kann eine einrichten" };
            return vec![section("", vec![setting("KI am Server", note, state("Keine", false), cx)], cx)];
        }
        let on = ai.on;
        let read = switch("ai-on", "Meine Belege lesen lassen", on, cx).when(self.settings.busy, |d| d.opacity(0.5)).on_click(cx.listener(move |this, _, _, cx| {
            let client = this.client.clone();
            this.at_server("", async move { client.set_ai(!on).await }, cx);
        }));
        let mut rows = vec![
            setting("KI am Server", ai.problem.clone(), if ai.problem.is_empty() { state("Antwortet", true) } else { state("Antwortet nicht", false) }, cx),
            setting("Meine Belege lesen lassen", if on { "" } else { "Betrag, Datum und Kategorie trägst du selbst ein" }, read, cx),
        ];
        if !ai.models.is_empty() {
            let name = if ai.model.is_empty() { "Das laufende".to_string() } else { ai.model.clone() };
            let pick = button("model", Kind::Plain, cx).relative().max_w(px(300.)).child(self.anchor("model")).child(div().min_w_0().truncate().child(name)).child(icon("caret-down").size(px(12.)).text_color(t.muted)).on_click(cx.listener(|this, _, w, cx| this.choose_model(w, cx)));
            rows.push(setting("Modell", "Gilt für alle", pick, cx));
        } else if !ai.model.is_empty() {
            rows.push(fact("Modell", ai.model.clone(), cx));
        }
        rows.push(fact("Diktat", if self.state.dictation { "Verfügbar" } else { "Nicht eingerichtet" }, cx));
        vec![section("", rows, cx)]
    }

    fn part_storage(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let t = cx.look().clone();
        let rows = |s: &Stored, cx: &App| vec![fact("Belege", s.receipts.to_string(), cx), fact("Dateien", s.files.to_string(), cx), fact("Platz", format::size(s.bytes), cx)];
        let mut all = vec![];
        match &self.settings.account {
            Some(a) => {
                all.push(section(if a.all.is_some() { "Meine Belege auf dem Server" } else { "Auf dem Server" }, rows(&a.own, cx), cx));
                if let Some(c) = &a.all {
                    all.push(section("Ganze Firma", rows(c, cx), cx));
                }
            }
            None => all.push(section("Auf dem Server", vec![setting("Belege", "", self.pending(cx), cx)], cx)),
        }
        if let Some((here, free)) = &self.settings.room {
            let mut rows = rows(here, cx);
            if let Some(n) = self.state.policy.free_after {
                rows.push(fact("Freigeben, was ungeöffnet bleibt", format!("Nach {}", days(n)), cx));
            }
            // everybody else's devices do it by themselves, if the admins want that
            if free.bytes > 0 && self.state.me.admin {
                let b = disabled(button("free-room", Kind::Plain, cx), self.settings.busy).child(format!("{} freigeben", format::size(free.bytes))).on_click(cx.listener(|this, _, _, cx| this.free_room(cx)));
                rows.push(setting("Platz schaffen", "Was auf dem Server liegt, wird beim Öffnen wieder geladen", b, cx));
            }
            all.push(section("Auf diesem Computer", rows, cx));
        } else {
            all.push(div().child(spinner(16., t.muted)));
        }
        all
    }

    fn part_company(&self, cx: &mut Context<Self>) -> Vec<Div> {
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
        let lists = ["Kategorien", "Kostenstellen", "Kunden und Projekte"].into_iter().zip(counts).enumerate().map(|(i, (name, n))| {
            let b = button(("to-list", i), Kind::Plain, cx).child("Bearbeiten").on_click(cx.listener(move |this, _, w, cx| this.show_list(i, w, cx)));
            setting(name, n.to_string(), b, cx)
        }).collect();
        let mut all = vec![section("Personen", people, cx), section("Listen", lists, cx), section("Löschen und Speicher", self.policy_rows(cx), cx)];
        if let Some(f) = rates::find(&s.rates, "", self.today()) {
            let money = |c| format::money(c, "EUR");
            all.push(section("Tagegeld in Deutschland", vec![fact("Ganzer Tag", money(f.rate.full), cx), fact("An- und Abreise", money(f.rate.part), cx), fact("Nacht ohne Beleg", money(f.rate.night), cx)], cx));
        }
        all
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
            setting_or_below("Eigene Belege und Reisen löschen", "Geprüftes bleibt immer, Admins dürfen den Rest löschen", delete, cx),
            setting("Alles auf einmal löschen", "Trennt auch alle Geräte der Person", clear, cx),
            setting_or_below("Platz auf Geräten freigeben", "Was so lange ungeöffnet blieb und auf dem Server liegt", free, cx),
        ]
    }

    fn part_keys(&self, cx: &mut Context<Self>) -> Vec<Div> {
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
                row("Leiste ein- und ausklappen", &[keys("B")], cx),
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

    fn part_about(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let t = cx.look().clone();
        let quiet = |s: String| div().text_color(t.mid).child(s).into_any_element();
        let look = |cx: &mut Context<Self>| button("update-look", Kind::Plain, cx).child("Nach Updates suchen").on_click(cx.listener(|this, _, w, cx| this.look_for_update(w, cx))).into_any_element();
        let installed = crate::update::is_installed();
        let (note, control) = match &self.update {
            Update::Looking => (String::new(), spinner(16., t.muted).into_any_element()),
            Update::Loading(v) => (format!("Version {v} wird geladen"), spinner(16., t.muted).into_any_element()),
            Update::Ready(o, _) => (format!("Version {} ist da", o.version), button("update-now", Kind::Primary, cx).child("Neu starten").on_click(cx.listener(|this, _, w, cx| this.install_update(w, cx))).into_any_element()),
            Update::Failed(e) => (e.clone(), look(cx)),
            Update::None if installed => (String::new(), look(cx)),
            Update::None => (String::new(), quiet("Ohne Installer gestartet".into())),
        };
        let mut rows = vec![fact("Version", env!("CARGO_PKG_VERSION"), cx), setting("Updates", note, control, cx)];
        if installed {
            rows.push(setting("Von selbst suchen", "", switch("auto-update", "Von selbst suchen", self.prefs.auto_update, cx).on_click(cx.listener(|this, _, _, cx| this.prefer(|p| p.auto_update ^= true, cx))), cx));
        }
        let link = |id: &'static str, to: String, cx: &App| button(id, Kind::Plain, cx).child(icon("arrow-square-out").size(px(15.)).text_color(t.muted)).child("Öffnen").on_click(move |_, _, cx| cx.open_url(&to));
        let more = vec![
            setting("Anleitung", "", link("guide", format!("{PROJECT}/blob/main/docs/GUIDE.de.md"), cx), cx),
            setting("Fehler melden", "", link("issues", format!("{PROJECT}/issues"), cx), cx),
            setting("Quelltext und Lizenz", "MIT. Schriften unter OFL, Icons von Phosphor", link("source", PROJECT.into(), cx), cx),
        ];
        vec![section("", rows, cx), section("Mehr", more, cx)]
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
}
