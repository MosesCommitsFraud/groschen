//! The window: the bar on the left, the strip above, the panel with the page, and what floats above them.

use crate::fields::Form;
use crate::list::{ListState, Place};
use crate::picture::Viewer;
use crate::compose::Purpose;
use crate::popup::{Choice, Popup};
use crate::prefs::Prefs;
use crate::theme::{self, BAR, CONTROL, EDGE, GAP, HEAD, Look as _, PANEL, RADIUS, SIDE, TITLE_BAR, Type as _, alpha, glide};
use crate::ui::*;
use chrono::NaiveDate;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::{Client, Standing, State};
use groschen_model::people::Access;
use groschen_model::{Action, Receipt, Status, overview, payout};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

actions!(desk, [Find, Add, Dictate, Files, Paste, Cancel, Remove, Check, TakeBack, All, Up, Down, UpMore, DownMore, PageUp, PageDown, First, Last, NextPage, PreviousPage, Enter]);

/// Strg, and ⌘ on a Mac.
macro_rules! main_key {
    ($k:literal) => {
        if cfg!(target_os = "macos") { concat!("cmd-", $k) } else { concat!("ctrl-", $k) }
    };
}
pub(crate) use main_key;

pub fn bind_keys(cx: &mut App) {
    let list = Some("List && !Input");
    cx.bind_keys([
        KeyBinding::new(main_key!("f"), Find, Some("Desk")),
        KeyBinding::new(main_key!("n"), Add, Some("Desk")),
        KeyBinding::new(main_key!("o"), Files, Some("Desk")),
        KeyBinding::new(main_key!("d"), Dictate, Some("Desk")),
        KeyBinding::new(main_key!("v"), Paste, Some("Desk && !Input")),
        KeyBinding::new(main_key!("enter"), Check, Some("Desk")),
        KeyBinding::new("escape", Cancel, Some("Desk")),
        KeyBinding::new(main_key!("z"), TakeBack, Some("Desk && !Input")),
        KeyBinding::new("alt-pagedown", NextPage, Some("Desk")),
        KeyBinding::new("alt-pageup", PreviousPage, Some("Desk")),
        KeyBinding::new(main_key!("a"), All, list),
        KeyBinding::new("delete", Remove, list),
        KeyBinding::new("backspace", Remove, list),
        KeyBinding::new("up", Up, list),
        KeyBinding::new("down", Down, list),
        KeyBinding::new("shift-up", UpMore, list),
        KeyBinding::new("shift-down", DownMore, list),
        KeyBinding::new("pageup", PageUp, list),
        KeyBinding::new("pagedown", PageDown, list),
        KeyBinding::new("home", First, list),
        KeyBinding::new("end", Last, list),
        KeyBinding::new("enter", Enter, list),
    ]);
}

/// An entry of the bar on the left.
const ENTRY: f32 = 32.;
/// More trips than these are only on their own page.
const TRIPS: usize = 6;

/// A short message at the bottom, perhaps with a way back.
pub struct Toast {
    pub text: String,
    pub undo: Option<Vec<Action>>,
    seq: u64,
}

/// From this width of the window on the bar stands on the left.
const SIDE_FROM: f32 = 860.;
/// Below this width a page shows one thing at a time: the list of trips, or the trip.
const TWO_FROM: f32 = 760.;
/// The sheet with a receipt, and what its fields need of it. What is left is for the picture.
const SHEET: f32 = 800.;
const FIELDS: f32 = 456.;
/// Less than this beside the fields is too narrow for a picture, which then goes above them.
const PICTURE: f32 = 260.;
const SLIDE_OUT: Duration = Duration::from_millis(170);

/// What the window shows below its title bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Receipts,
    Trips,
    Payouts,
    People,
    Lists,
    Settings,
}

impl Page {
    fn name(self) -> &'static str {
        match self {
            Page::Receipts => "Belege",
            Page::Trips => "Reisen",
            Page::Payouts => "Auszahlen",
            Page::People => "Personen",
            Page::Lists => "Listen",
            Page::Settings => "Einstellungen",
        }
    }
}

pub struct Desk {
    pub client: Arc<Client>,
    pub state: Arc<State>,
    pub prefs: Prefs,
    /// Today. Not the real one in the preview, whose receipts are always from the same month.
    pub clock: NaiveDate,
    pub focus: FocusHandle,
    pub list_focus: FocusHandle,
    pub list: ListState,
    pub search: Entity<InputState>,
    /// The receipt on the sheet.
    pub open: Option<String>,
    /// Counts the sheets, so that each one slides in once.
    sheets: usize,
    /// The receipt whose sheet is just sliding out.
    leaving: Option<String>,
    pub form: Form,
    pub page: Page,
    pub trips: crate::trips::TripForm,
    pub payouts: crate::payouts::Payouts,
    pub people: crate::people::People,
    pub lists: crate::lists::ListsPage,
    pub settings: crate::settings::Settings,
    pub viewer: Entity<Viewer>,
    pub popup: Option<Popup>,
    pub toast: Option<Toast>,
    toasts: u64,
    /// Where elements that something opens under were drawn last.
    pub anchors: Rc<RefCell<HashMap<SharedString, Bounds<Pixels>>>>,
    /// Files held over the window.
    pub hover: Option<crate::add::Hover>,
    /// Files being read and converted.
    pub preparing: usize,
    /// How wide the bar with the pages is in this frame.
    pub side_w: f32,
    pub compose: Option<crate::compose::Compose>,
    pub dialog: Option<crate::dialog::Dialog>,
    pub export: Option<crate::export::Export>,
    pub update: crate::update::Update,
    /// Windows Hello or Touch ID is being asked.
    asking: bool,
    pub connect: crate::connect::Connect,
    /// A state made up for a screenshot, which the client knows nothing of.
    pub posed: bool,
    _subs: Vec<Subscription>,
}

impl Desk {
    pub fn new(client: Arc<Client>, changed: futures::channel::mpsc::UnboundedReceiver<()>, prefs: Prefs, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Belege suchen"));
        let mut subs = vec![cx.subscribe_in(&search, window, |this, i, e: &InputEvent, window, cx| match e {
            InputEvent::Change => {
                this.list.filter.search = i.read(cx).value().to_string();
                // what is found has to be seen
                if !this.list.filter.search.is_empty() && (this.page != Page::Receipts || this.open.is_some()) {
                    if this.page != Page::Receipts {
                        this.take_everything(window, cx);
                        this.page = Page::Receipts;
                    }
                    this.open(None, window, cx);
                }
                this.arrange(cx);
            }
            _ => cx.notify(),
        })];
        let me = cx.weak_entity();
        subs.push(cx.intercept_keystrokes(move |e, window, cx| {
            let used = me.update(cx, |this, cx| this.popup_key(&e.keystroke, window, cx)).unwrap_or(false);
            if used {
                cx.stop_propagation();
            }
        }));
        subs.push(cx.observe_window_appearance(window, |this, window, cx| this.apply_theme(window, cx)));
        subs.push(cx.observe_window_activation(window, |this, window, cx| {
            this.client.set_active(window.is_window_active());
            this.turn_page_of_calendar(cx);
            if window.is_window_active() {
                this.look_for_people(window, cx);
            }
        }));
        // whoever starts the app has not shown yet who they are
        if prefs.confirm_all && !client.is_demo() {
            client.show_all(false);
        }
        let clock = if client.is_demo() { NaiveDate::from_ymd_opt(2027, 1, 21).unwrap_or_default() } else { chrono::Local::now().date_naive() };
        let mut list = ListState::default();
        list.by = prefs.grouped.and_then(|g| overview::GroupBy::ALL.get(g).copied());
        let mut this = Self {
            state: client.state(),
            clock,
            focus: cx.focus_handle(),
            list_focus: cx.focus_handle().tab_stop(true),
            list,
            search,
            open: None,
            sheets: 0,
            leaving: None,
            form: Form::new(window, cx),
            page: Page::default(),
            trips: crate::trips::TripForm::new(window, cx),
            payouts: Default::default(),
            people: crate::people::People::new(window, cx),
            lists: Default::default(),
            settings: Default::default(),
            viewer: cx.new(|_| Viewer::new(client.clone())),
            popup: None,
            toast: None,
            toasts: 0,
            anchors: Default::default(),
            hover: None,
            compose: None,
            dialog: None,
            export: None,
            update: Default::default(),
            asking: false,
            preparing: 0,
            side_w: 0.,
            connect: crate::connect::Connect::new(window, cx),
            client,
            prefs,
            posed: false,
            _subs: subs,
        };
        this.note_number();
        this.arrange(cx);
        window.focus(&this.list_focus, cx);
        this.look_for_people(window, cx);
        this.listen(changed, window, cx);
        this.watch_updates(window, cx);
        #[cfg(windows)]
        Self::listen_to_drops(window, cx);
        this
    }

    /// Takes over what the client reports, several changes at once.
    fn listen(&self, mut changed: futures::channel::mpsc::UnboundedReceiver<()>, window: &mut Window, cx: &mut Context<Self>) {
        use futures::StreamExt as _;
        cx.spawn_in(window, async move |this, cx| {
            while changed.next().await.is_some() {
                while let Ok(()) = changed.try_recv() {}
                if this.update_in(cx, |this, window, cx| this.refresh(window, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.posed {
            return;
        }
        let before = self.state.standing;
        self.state = self.client.state();
        self.note_number();
        // what had the keyboard is gone with the page it was on
        if before != self.state.standing {
            window.focus(if self.state.standing == Standing::Ready { &self.list_focus } else { &self.focus }, cx);
            self.page = Page::Receipts;
        }
        self.arrange(cx);
        if self.open.is_some() && self.open_receipt().is_none() {
            self.open = None;
        }
        self.show_open(window, cx);
        self.fill_trip(window, cx);
        if self.page == Page::Lists {
            self.fill_lists(false, window, cx);
        }
        if self.page == Page::Payouts {
            self.choose_payout_if_gone(window);
        }
        if !self.people.is_loaded() {
            self.look_for_people(window, cx);
        }
        // somebody is an admin no longer
        if !self.pages().contains(&self.page) && self.page != Page::Settings {
            self.go(Page::Receipts, window, cx);
        }
        cx.notify();
    }

    /// How wide the bar with the pages is: there is none in a narrow window and before anything is connected.
    pub fn side(&self, window: &Window) -> f32 {
        if self.state.standing == Standing::Ready && f32::from(window.viewport_size().width) >= SIDE_FROM { SIDE } else { 0. }
    }

    /// The width beside the bar.
    pub fn width(&self, window: &Window) -> f32 {
        f32::from(window.viewport_size().width) - self.side(window)
    }

    /// Whether there is only room for one thing at a time.
    pub fn is_narrow(&self, window: &Window) -> bool {
        self.side(window) == 0. && self.width(window) < TWO_FROM
    }

    /// Of the sheet with the open receipt.
    pub fn sheet_width(&self, window: &Window) -> f32 {
        let w = self.width(window) - if self.side(window) > 0. { GAP } else { 0. };
        if self.open_receipt().is_some_and(|r| r.files.is_empty()) {
            return if w < SHEET { w } else { 560. };
        }
        // a large window gives the picture more room
        if w < SHEET + 40. { w } else { (w * 0.7).clamp(SHEET, 1120.) }
    }

    fn pages(&self) -> Vec<Page> {
        let mut p = vec![Page::Receipts, Page::Trips];
        if self.state.me.admin {
            // who sees only their own receipts would pay only themselves
            p.extend(self.state.all.then_some(Page::Payouts));
            p.extend([Page::People, Page::Lists]);
        }
        p
    }

    /// What is typed somewhere but not taken yet.
    fn take_everything(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_all(window, cx);
        self.take_trip(window, cx);
        match self.page {
            Page::People => self.take_name(window, cx),
            Page::Lists => self.take_lists(window, cx),
            _ => {}
        }
    }

    /// Admins: everybody's receipts, or only one's own.
    pub fn switch_all(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        if all == self.state.all || self.asking {
            return;
        }
        self.take_everything(window, cx);
        if all && self.prefs.confirm_all && !self.client.is_demo() {
            return self.ask_presence("Alle Belege zeigen", |this, _, _| this.client.show_all(true), window, cx);
        }
        self.client.show_all(all);
        self.refresh(window, cx);
    }

    /// Whether the receipts of everybody are only shown to whoever can prove to be the one at this computer.
    pub fn toggle_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking {
            return;
        }
        let turn = |this: &mut Self, _: &mut Window, _: &mut Context<Self>| {
            this.prefs.confirm_all ^= true;
            this.prefs.save();
        };
        // or anybody could switch it off first
        if self.prefs.confirm_all && !self.client.is_demo() {
            return self.ask_presence("Abfrage ausschalten", turn, window, cx);
        }
        turn(self, window, cx);
        cx.notify();
    }

    fn ask_presence(&mut self, why: &'static str, then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = true;
        let handle = crate::platform::presence::handle(window);
        cx.spawn_in(window, async move |this, cx| {
            let yes = cx.background_spawn(async move { crate::platform::presence::confirm(handle, why) }).await;
            this.update_in(cx, |this, w, cx| {
                this.asking = false;
                if yes {
                    then(this, w, cx);
                    this.refresh(w, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.take_everything(window, cx);
        self.page = page;
        match page {
            Page::People => self.load_people(window, cx),
            Page::Lists => self.fill_lists(true, window, cx),
            Page::Settings => self.load_devices(cx),
            Page::Payouts => self.choose_payout_if_gone(window),
            _ => {}
        }
        if page == Page::Trips && self.open_trip().is_none() && !self.is_narrow(window) {
            let first = self.state.trips.iter().filter(|t| t.deleted.is_none()).max_by_key(|t| t.start).map(|t| t.id.clone());
            self.show_trip(first, window, cx);
        }
        window.focus(if page == Page::Receipts { &self.list_focus } else { &self.focus }, cx);
        cx.notify();
    }

    /// From another page.
    pub fn go_to_receipt(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.go(Page::Receipts, window, cx);
        self.show_new(id, window, cx);
    }

    pub fn today(&self) -> NaiveDate {
        self.clock
    }

    fn turn_page_of_calendar(&mut self, cx: &mut Context<Self>) {
        let now = chrono::Local::now().date_naive();
        if !self.client.is_demo() && now != self.clock {
            self.clock = now;
            self.arrange(cx);
        }
    }

    pub fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        theme::install(theme::Tokens::of(self.prefs.theme, window.appearance()), cx);
        window.refresh();
    }

    /// The window is about to close.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_everything(window, cx);
        if self.client.is_demo() {
            return;
        }
        let b = window.window_bounds();
        self.prefs.maximized = matches!(b, WindowBounds::Maximized(_));
        let b = b.get_bounds();
        self.prefs.window = Some([b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from));
        self.prefs.save();
    }

    // ---- receipts

    pub fn open_receipt(&self) -> Option<&Receipt> {
        self.open.as_ref().and_then(|o| self.state.receipt(o))
    }

    pub fn open(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.open == id {
            return;
        }
        self.take_all(window, cx);
        let before = std::mem::replace(&mut self.open, id);
        match (&self.open, before) {
            (Some(_), None) => {
                self.sheets += 1;
                self.leaving = None;
            }
            (None, before) => {
                self.leaving = before;
                let sheet = self.sheets;
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SLIDE_OUT).await;
                    this.update(cx, |this, cx| {
                        if this.sheets == sheet && this.leaving.take().is_some() {
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .detach();
            }
            _ => {}
        }
        if self.open.is_some() {
            self.list.at = self.open.clone();
        }
        self.show_open(window, cx);
        cx.notify();
    }

    fn show_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fill_form(window, cx);
        if let Some(r) = self.open_receipt().cloned() {
            self.viewer.update(cx, |v, cx| v.show(&r.id, &r.files, cx));
        }
    }

    /// Changes something, and says so when that is not possible.
    pub fn act(&mut self, a: Action, cx: &mut Context<Self>) -> bool {
        let done = self.client.act(a);
        self.state = self.client.state();
        self.arrange(cx);
        match done {
            Ok(()) => true,
            Err(e) => {
                self.say(e.to_string(), cx);
                false
            }
        }
    }

    /// Lets go of receipts, with a way back.
    pub fn remove(&mut self, ids: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let all = self.listed();
        let next = all.iter().position(|i| ids.contains(i)).and_then(|at| all[at..].iter().chain(all[..at].iter().rev()).find(|i| !ids.contains(i))).cloned();
        let gone: Vec<String> = ids.into_iter().filter(|id| self.act(Action::Delete { receipt: id.clone() }, cx)).collect();
        if gone.is_empty() {
            return;
        }
        self.list.picked.clear();
        if self.open.as_ref().is_some_and(|o| gone.contains(o)) {
            self.open(next, window, cx);
        } else if self.list.at.is_none() {
            self.list.at = next;
        }
        let text = if gone.len() == 1 { "Beleg gelöscht".into() } else { format!("{} Belege gelöscht", gone.len()) };
        self.toast(text, Some(gone.into_iter().map(|receipt| Action::Restore { receipt }).collect()), cx);
    }

    /// Admins: the selection, or the open receipt, is fine.
    pub fn check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.state.me.admin {
            return;
        }
        self.take_all(window, cx);
        let ids: Vec<String> = self.chosen_receipts().into_iter().filter(|i| self.state.receipt(i).is_some_and(|r| !r.status.is_closed())).collect();
        let single = self.list.picked.is_empty();
        let next = self.open.as_ref().or(self.list.at.as_ref()).and_then(|o| { let all = self.listed(); all.iter().position(|i| i == o).and_then(|i| all.get(i + 1).cloned()) });
        let mut done = 0;
        for receipt in ids {
            done += self.act(Action::SetStatus { receipt, status: Status::Checked, text: String::new() }, cx) as usize;
        }
        if done > 1 {
            self.toast(format!("{done} Belege geprüft"), None, cx);
        }
        // one after the other, without the mouse
        if single && done == 1 && let Some(n) = next {
            self.reveal(&n);
            if self.open.is_some() {
                self.open(Some(n), window, cx);
            } else {
                self.list.at = Some(n);
            }
        } else {
            self.show_open(window, cx);
        }
    }

    pub fn open_more(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.open_receipt().cloned() else { return };
        let mut c = vec![];
        if self.may_edit(&r) {
            c.push(Choice::new("files", "Datei hinzufügen").icon("paperclip"));
            if r.files.len() > 1 {
                c.push(Choice::new("drop-file", "Diese Datei entfernen").icon("minus"));
            }
            if !r.files.is_empty() && self.state.ai {
                c.push(Choice::new("read", "Neu lesen").icon("arrow-clockwise"));
            }
        }
        if !r.status.is_closed() {
            c.push(Choice::new("delete", "Löschen").icon("trash").detail("Entf").danger().line());
        }
        let id = r.id.clone();
        self.choose(
            "more",
            c,
            "",
            false,
            move |this, v, w, cx| match v {
                "files" => this.choose_files_for(Some(id.clone()), w, cx),
                "drop-file" => {
                    let file = this.viewer.read(cx).page().and_then(|p| this.state.receipt(&id)?.files.get(p.file)).map(|f| f.id.clone());
                    if let Some(file) = file {
                        this.act(Action::RemoveFile { receipt: id.clone(), file }, cx);
                        this.refresh(w, cx);
                    }
                }
                "read" => {
                    this.act(Action::Read { receipt: id.clone() }, cx);
                }
                _ => this.remove(vec![id.clone()], w, cx),
            },
            window,
            cx,
        );
    }

    pub fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |i, cx| i.set_value("", window, cx));
        self.list.filter.search.clear();
        self.arrange(cx);
    }

    /// Esc: step by step back to the list.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Receipts {
            let one = self.is_narrow(window);
            if self.page == Page::Lists && self.undo_list(window, cx) || self.page == Page::People && self.undo_name(window, cx) {
                window.focus(&self.focus, cx);
            } else if one && self.page == Page::Trips && self.trips.open.is_some() {
                self.show_trip(None, window, cx);
            } else if one && self.page == Page::Payouts && self.payouts.open.is_some() {
                self.choose_payout(None, cx);
            } else if one && self.page == Page::People && self.leave_person(window, cx) {
                cx.notify();
            } else {
                self.go(Page::Receipts, window, cx);
            }
            return;
        }
        if self.undo_typing(window, cx) {
            return;
        }
        let searching = self.search.read(cx).focus_handle(cx).is_focused(window);
        if self.form.typing(window, cx) {
            window.focus(&self.list_focus, cx);
        } else if self.open.is_some() && !searching {
            self.open(None, window, cx);
            window.focus(&self.list_focus, cx);
        } else if !self.list.filter.search.is_empty() {
            self.clear_search(window, cx);
            window.focus(&self.list_focus, cx);
        } else if !self.list.picked.is_empty() {
            self.list.picked.clear();
        } else {
            window.focus(&self.list_focus, cx);
        }
        cx.notify();
    }

    // ---- messages

    pub fn say(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.toast(text.into(), None, cx);
    }

    pub fn toast(&mut self, text: String, undo: Option<Vec<Action>>, cx: &mut Context<Self>) {
        self.toasts += 1;
        let seq = self.toasts;
        let time = Duration::from_secs(if undo.is_some() { 8 } else { 5 });
        self.toast = Some(Toast { text, undo, seq });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            this.update(cx, |this, cx| {
                if this.toast.as_ref().is_some_and(|t| t.seq == seq) {
                    this.toast = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn take_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(undo) = self.toast.as_mut().and_then(|t| t.undo.take()) else { return };
        self.toast = None;
        let first = undo.first().filter(|a| !a.is_payout()).map(|a| a.target().to_string());
        for a in undo {
            self.act(a, cx);
        }
        if let Some(f) = first {
            self.open(Some(f.clone()), window, cx);
            self.reveal(&f);
        } else {
            self.refresh(window, cx);
        }
    }

    // ---- drawing

    /// Remembers where its parent is, for [`Desk::choose`]. The parent has to be `relative`.
    pub fn anchor(&self, key: impl Into<SharedString>) -> Canvas<()> {
        let (key, map) = (key.into(), self.anchors.clone());
        canvas(
            move |b, _, _| {
                map.borrow_mut().insert(key, b);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// What is going on besides what one is doing. `short`: without words where the icon says it.
    fn notices(&self, short: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.look().clone();
        let mut all = vec![];
        if let crate::update::Update::Ready(o, _) = &self.update {
            all.push(button("update", Kind::Quiet, cx).occlude().text_color(t.accent).child(icon("arrow-circle-up")).when(!short, |b| b.child("Aktualisieren")).tip(format!("Version {} ist da. Groschen startet dafür kurz neu.", o.version)).on_click(cx.listener(|this, _, w, cx| this.install_update(w, cx))).into_any_element());
        }
        if self.state.standing == Standing::Ready && !self.state.online {
            all.push(div().id("offline").occlude().flex().h(px(CONTROL)).items_center().gap(px(6.)).px(px(if short { 0. } else { 10. })).text_color(t.muted).child(icon("cloud-slash")).when(!short, |d| d.child("Offline")).tip("Änderungen werden übertragen, sobald der Server erreichbar ist").into_any_element());
        }
        if self.preparing > 0 {
            let text = if self.preparing == 1 { "Datei wird vorbereitet".to_string() } else { format!("{} Dateien werden vorbereitet", self.preparing) };
            all.push(div().flex().min_w_0().h(px(CONTROL)).items_center().gap(px(6.)).px(px(if short { 0. } else { 10. })).text_color(t.muted).child(spinner(16., t.muted)).child(div().min_w_0().truncate().child(text)).into_any_element());
        }
        all
    }

    /// The bar of a window that is too narrow for the one on the left, or not connected yet.
    fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.look().clone();
        let mac = cfg!(target_os = "macos");
        let ready = self.state.standing == Standing::Ready;
        // nothing on the system's side of the bar swallows the first click: see `caption`
        div()
            .flex()
            .h(px(TITLE_BAR))
            .flex_shrink_0()
            .items_center()
            .gap(px(8.))
            .drag()
            .pl(px(if mac && !window.is_fullscreen() { 84. } else { 16. }))
            .when(!mac, |d| d.child(img("app/icon-small.svg").size(px(20.)).flex_shrink_0()).when(!ready, |d| d.child(div().strong().child("Groschen"))))
            .when(ready, |d| d.child(button("pages", Kind::Quiet, cx).occlude().relative().px(px(8.)).text_color(t.ink).child(self.anchor("pages")).child(self.page.name()).child(icon("caret-down").size(px(12.)).text_color(t.muted)).on_click(cx.listener(|this, _, w, cx| this.open_pages(w, cx)))))
            .child(div().flex_1().h_full())
            .children(self.notices(true, cx))
            .when(ready, |d| d.child(button("add", Kind::Primary, cx).occlude().w(px(CONTROL)).px_0().child(icon("plus").size(px(14.))).tip(if mac { "Neuer Beleg (⌘N)" } else { "Neuer Beleg (Strg+N)" }).on_click(cx.listener(|this, _, w, cx| this.open_add(w, cx)))))
            .child(div().w(px(if mac { 8. } else { 4. })).flex_shrink_0())
            .when(!mac, |d| d.child(caption(window.is_maximized(), cx)))
    }

    /// The strip above the panel, by which the window is moved.
    fn strip(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let focused = self.search.read(cx).focus_handle(cx).is_focused(window);
        div()
            .flex()
            .h(px(TITLE_BAR))
            .flex_shrink_0()
            .items_center()
            .drag()
            .child(self.search_box(focused, cx).w(px(340.)).flex_shrink_1())
            .child(div().flex_1().min_w(px(24.)).h_full())
            .when(cfg!(not(target_os = "macos")), |d| d.child(caption(window.is_maximized(), cx)))
    }

    /// Where the receipts are: by what has to be done, by trip, by person.
    fn sidebar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let mac = cfg!(target_os = "macos");
        let admin = self.state.me.admin;
        let company = if self.state.company.is_empty() { "Groschen".to_string() } else { self.state.company.clone() };
        let listed = self.page == Page::Receipts;
        // rows are added from top to bottom, so that the plate below the chosen one knows where to go
        let mut rows: Vec<AnyElement> = vec![];
        let (mut y, mut chosen) = (0f32, None);
        let line = |id: SharedString, on: bool, cx: &mut Context<Self>| {
            let t = cx.look().clone();
            div()
                .id(id)
                .relative()
                .flex()
                .h(px(ENTRY))
                .flex_shrink_0()
                .items_center()
                .gap(px(10.))
                .px(px(10.))
                .rounded(px(RADIUS))
                .border_1()
                .border_color(transparent_black())
                .cursor_pointer()
                .tab_index(0)
                .role(Role::Tab)
                .focus_visible(|s| s.border_color(t.accent))
                .map(|d| if on { d.text_color(t.ink).strong() } else { d.text_color(t.mid).hover(|s| s.bg(t.hover).text_color(t.ink)) })
        };
        let sign = |e: AnyElement| div().flex().size(px(20.)).flex_shrink_0().items_center().justify_center().child(e);
        let label = |s: String| div().flex_1().min_w_0().truncate().child(s);
        let number = |n: usize, color: Hsla| div().small().digits().font_weight(FontWeight::NORMAL).text_color(color).child(n.to_string());

        let mut counts = self.place_counts();
        for (i, place) in Place::STATES.into_iter().enumerate() {
            // whoever pays wants to see people and sums here instead of single receipts
            let pays = place == Place::Refund && admin && self.state.all;
            if pays {
                counts[i] = self.dues().len();
            }
            let on = if pays { self.page == Page::Payouts } else { listed && self.list.place == place };
            if on {
                chosen = Some(y);
            }
            let hot = place == Place::Turn && counts[i] > 0;
            let color = if hot { t.warn } else if on { t.accent } else { t.muted };
            let (name, sign) = (if pays { Page::Payouts.name().into() } else { self.place_name(&place) }, sign(icon(place.icon()).size(px(18.)).text_color(color).into_any_element()));
            rows.push(line(format!("place-{i}").into(), on, cx).child(sign).child(label(name)).when(counts[i] > 0 || i == 0, |d| d.child(number(counts[i], if hot { t.warn } else { t.muted }))).on_click(cx.listener(move |this, _, w, cx| if pays { this.go(Page::Payouts, w, cx) } else { this.go_place(place.clone(), w, cx) })).into_any_element());
            y += ENTRY;
        }
        // the heading leads to the page with all of them
        let heading = |page: Page, y: &mut f32, chosen: &mut Option<f32>, cx: &mut Context<Self>| {
            let on = self.page == page;
            *y += 14.;
            if on {
                *chosen = Some(*y);
            }
            *y += ENTRY;
            let group = SharedString::from(page.name());
            line(group.clone(), on, cx)
                .group(group.clone())
                .mt(px(14.))
                .when(!on, |d| d.small().text_color(t.muted))
                .child(label(page.name().into()))
                .child(div().text_color(t.muted).when(!on, |d| d.opacity(0.6).group_hover(group, |s| s.opacity(1.))).child(icon("caret-right").size(px(12.))))
                .on_click(cx.listener(move |this, _, w, cx| this.go(page, w, cx)))
                .into_any_element()
        };
        let mut trips: Vec<_> = self.state.trips.iter().filter(|t| t.deleted.is_none()).collect();
        trips.sort_by_key(|t| (std::cmp::Reverse(t.start), &t.id));
        rows.push(heading(Page::Trips, &mut y, &mut chosen, cx));
        for trip in trips.into_iter().take(TRIPS) {
            let place = Place::Trip(trip.id.clone());
            let on = listed && self.list.place == place;
            if on {
                chosen = Some(y);
            }
            let of: Vec<_> = self.state.receipts.iter().filter(|r| r.deleted.is_none() && r.fields.trip == trip.id).collect();
            let done = of.iter().filter(|r| r.status.is_closed()).count();
            let share = if trip.status.is_closed() { 1. } else { done as f32 / of.len().max(1) as f32 };
            let name = self.place_name(&place);
            rows.push(line(format!("trip-{}", trip.id).into(), on, cx).child(sign(ring(share, cx).into_any_element())).child(label(name)).when(!of.is_empty(), |d| d.child(number(of.len(), t.muted))).on_click(cx.listener(move |this, _, w, cx| this.go_place(place.clone(), w, cx))).into_any_element());
            y += ENTRY;
        }
        if admin {
            rows.push(heading(Page::People, &mut y, &mut chosen, cx));
            let waiting = self.waiting();
            if waiting > 0 {
                let text = if waiting == 1 { "1 Anfrage".to_string() } else { format!("{waiting} Anfragen") };
                rows.push(line("waiting".into(), false, cx).text_color(t.warn).child(sign(icon("user").size(px(18.)).into_any_element())).child(label(text)).on_click(cx.listener(|this, _, w, cx| this.go(Page::People, w, cx))).into_any_element());
                y += ENTRY;
            }
            if self.state.all {
                for p in &self.state.people {
                    let n = self.state.receipts.iter().filter(|r| r.deleted.is_none() && r.person == p.id).count();
                    let place = Place::Person(p.id.clone());
                    let on = listed && self.list.place == place;
                    if p.access != Access::Active && n == 0 {
                        continue;
                    }
                    if on {
                        chosen = Some(y);
                    }
                    rows.push(line(format!("person-{}", p.id).into(), on, cx).child(sign(who(&p.id, &p.name, 20., cx).into_any_element())).child(label(p.name.clone())).child(number(n, t.muted)).on_click(cx.listener(move |this, _, w, cx| this.go_place(place.clone(), w, cx))).into_any_element());
                    y += ENTRY;
                }
            } else {
                rows.push(line("everybody".into(), false, cx).child(sign(icon("users").size(px(18.)).text_color(t.muted).into_any_element())).child(label("Belege aller zeigen".into())).on_click(cx.listener(|this, _, w, cx| this.switch_all(true, w, cx))).into_any_element());
            }
        }
        let plate = chosen.map(|y| {
            let (color, line, lift) = (t.plate, t.line, !t.dark);
            div().absolute().left_0().right_0().h(px(ENTRY)).py(px(1.)).child(div().size_full().rounded(px(RADIUS)).bg(color).border_1().border_color(line).when(lift, |d| d.shadow(vec![BoxShadow { color: hsla(0., 0., 0., 0.06), offset: point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.), inset: false }]))).with_spring("plate", SpringAnimation::new(SpringConfig::new(520., 42., 1.)).to(px(y)), |d, y| d.top(y))
        });
        let settings = self.page == Page::Settings;
        div()
            .flex()
            .flex_col()
            .w(px(SIDE))
            .h_full()
            .flex_shrink_0()
            .child(
                div().flex().h(px(TITLE_BAR)).flex_shrink_0().items_center().drag().pl(px(if mac && !window.is_fullscreen() { 80. } else { 12. })).pr(px(12.)).map(|d| {
                    let b = div().id("pages").occlude().relative().flex().flex_1().min_w_0().h(px(34.)).items_center().gap(px(10.)).px(px(8.)).rounded(px(RADIUS)).strong().when(!mac, |d| d.child(img("app/icon-small.svg").size(px(22.)).flex_shrink_0())).child(div().flex_1().min_w_0().truncate().child(company));
                    d.child(if admin { b.cursor_pointer().tab_index(0).role(Role::Button).hover(|s| s.bg(t.hover)).focus_visible(|s| s.bg(t.hover)).child(self.anchor("pages")).child(icon("caret-down").size(px(14.)).text_color(t.muted)).on_click(cx.listener(|this, _, w, cx| this.open_company(w, cx))) } else { b })
                }),
            )
            .child(div().id("places").flex_1().min_h_0().overflow_y_scroll().px(px(12.)).pt(px(10.)).child(div().relative().flex().flex_col().children(plate).children(rows)))
            .child(div().flex().flex_col().px(px(12.)).children(self.notices(false, cx)))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .h(px(36.))
                    .mb(px(8.))
                    .mt(px(6.))
                    .pl(px(20.))
                    .pr(px(12.))
                    .gap(px(10.))
                    .items_center()
                    .child(who(&self.state.me.id, &self.state.me.name, 24., cx))
                    .child(div().flex_1().min_w_0().truncate().text_color(t.mid).child(self.state.me.name.clone()))
                    .child(icon_button("settings", "gear", "Einstellungen", cx).when(settings, |b| b.bg(t.selected).text_color(t.ink)).on_click(cx.listener(|this, _, w, cx| this.go(Page::Settings, w, cx)))),
            )
    }

    /// Admins: what belongs to the company and not to a receipt.
    fn open_company(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let c = vec![Choice::new("people", "Personen").icon("users"), Choice::new("lists", "Listen").icon("tag"), if self.state.all { Choice::new("switch", "Nur meine Belege").icon("user").line() } else { Choice::new("switch", "Belege aller zeigen").icon("users").line() }];
        self.choose("pages", c, "", false, |this, v, w, cx| match v {
            "people" => this.go(Page::People, w, cx),
            "lists" => this.go(Page::Lists, w, cx),
            _ => this.switch_all(!this.state.all, w, cx),
        }, window, cx);
    }

    /// The name of a page and what can be done there. A narrow window has the name in its bar.
    pub fn page_head(&self, name: impl Into<SharedString>, below: impl Into<SharedString>, cx: &App) -> Div {
        let (name, below) = (name.into(), below.into());
        let t = cx.look();
        div().flex().h(px(HEAD)).flex_shrink_0().items_center().gap(px(8.)).px(px(EDGE)).child(div().flex_1().min_w_0().child(div().headline().truncate().child(name)).when(!below.is_empty(), |d| d.child(div().text_size(px(13.)).text_color(t.muted).truncate().child(below))))
    }

    /// All pages in one menu, where there is no room for them side by side.
    fn open_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.waiting();
        let mut pages = self.pages();
        pages.push(Page::Settings);
        let mut c: Vec<Choice> = pages.iter().map(|p| Choice::new(p.name(), p.name()).detail(if *p == Page::People && n > 0 { format!("{n} neu") } else { String::new() })).collect();
        if self.state.me.admin && matches!(self.page, Page::Receipts | Page::Trips) {
            c.push(Choice::new("switch", if self.state.all { "Nur meine Belege" } else { "Belege aller zeigen" }).line());
        }
        self.choose("pages", c, self.page.name(), false, move |this, v, w, cx| match pages.iter().find(|p| p.name() == v) {
            Some(p) => this.go(*p, w, cx),
            None => this.switch_all(!this.state.all, w, cx),
        }, window, cx);
    }

    /// Below the picture, at the height of what is done with the receipt.
    fn picture_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let t = cx.look().clone();
        let v = self.viewer.read(cx);
        let (at, n) = (v.at, v.pages.len());
        let (shows, fit) = (v.page().is_some_and(|p| p.picture.is_some()), v.is_fit());
        if n == 0 {
            return None;
        }
        let tool = |id: &'static str, name: &str, tip: &'static str, f: fn(&mut Viewer, &mut Context<Viewer>), cx: &mut Context<Self>| {
            let v = self.viewer.clone();
            icon_button(id, name, tip, cx).on_click(move |_, _, cx| v.update(cx, f))
        };
        Some(
            div()
                .flex()
                .h(px(BAR))
                .flex_shrink_0()
                .items_center()
                .gap(px(2.))
                .px(px(EDGE - 8.))
                .border_t_1()
                .border_color(t.line)
                .when(n > 1, |d| {
                    d.child(disabled(tool("page-back", "caret-left", "Vorige Seite", |v, cx| v.go(v.at.saturating_sub(1), cx), cx), at == 0))
                        .child(div().digits().text_color(t.muted).whitespace_nowrap().child(format!("{} / {n}", at + 1)))
                        .child(disabled(tool("page-on", "caret-right", "Nächste Seite", |v, cx| v.go(v.at + 1, cx), cx), at + 1 >= n))
                })
                .when(shows, |d| {
                    d.child(tool("smaller", "magnifying-glass-minus", "Kleiner", |v, cx| v.zoom_by(0.8, point(0., 0.), cx), cx))
                        .child(tool("larger", "magnifying-glass-plus", "Größer", |v, cx| v.zoom_by(1.25, point(0., 0.), cx), cx))
                        .when(!fit, |d| d.child(tool("fit", "arrows-in", "Einpassen", |v, cx| v.fit(cx), cx)))
                        .child(tool("turn", "arrow-clockwise", "Drehen", |v, cx| v.turn(cx), cx))
                })
                .child(div().flex_1())
                .child(icon_button("save-file", "download-simple", "Original speichern", cx).on_click(cx.listener(|this, _, w, cx| this.save_original(w, cx))))
                .child(icon_button("open-file", "arrow-square-out", "Mit dem Standardprogramm öffnen", cx).on_click(cx.listener(|this, _, w, cx| this.open_original(w, cx)))),
        )
    }

    /// What is done with a receipt once it is filled in.
    fn fields_foot(&self, r: &Receipt, cx: &mut Context<Self>) -> Option<Div> {
        let t = cx.look().clone();
        let d = div().flex().h(px(BAR)).flex_shrink_0().items_center().justify_end().gap(px(8.)).px(px(EDGE)).border_t_1().border_color(t.line);
        if !self.state.me.admin {
            // one after the other
            let next = self.next_to_fill().filter(|_| r.status == Status::Open && !r.is_to_fill())?;
            return Some(d.child(button("next-to-fill", Kind::Primary, cx).child("Nächster Beleg").on_click(cx.listener(move |this, _, w, cx| {
                this.reveal(&next);
                this.open(Some(next.clone()), w, cx);
                this.start_filling(w, cx);
            }))));
        }
        let set = |id: &'static str, kind: Kind, text: &'static str, to: Status, cx: &mut Context<Self>| {
            let receipt = r.id.clone();
            button(id, kind, cx).child(text).on_click(cx.listener(move |this, _, w, cx| {
                if to == Status::Checked {
                    this.check(w, cx);
                } else {
                    this.act(Action::SetStatus { receipt: receipt.clone(), status: to, text: String::new() }, cx);
                    this.show_open(w, cx);
                }
            }))
        };
        let id = r.id.clone();
        let reject = button("reject", Kind::Quiet, cx).ml(px(-12.)).child("Ablehnen").on_click(cx.listener(move |this, _, w, cx| this.compose(Purpose::Reject(vec![id.clone()]), false, w, cx)));
        Some(match r.status {
            Status::Checked => {
                let id = r.id.clone();
                d.child(set("reopen", Kind::Plain, "Wieder öffnen", Status::Open, cx)).when(payout::is_due(r), |d| d.child(button("refund", Kind::Primary, cx).child("Ausgezahlt").on_click(cx.listener(move |this, _, w, cx| this.pay_these(std::slice::from_ref(&id), w, cx)))))
            }
            Status::Refunded if r.paid.is_some() => {
                let id = r.paid.as_ref().map(|p| p.payout.clone()).unwrap_or_default();
                d.child(button("unpay", Kind::Plain, cx).child("Auszahlung zurücknehmen").on_click(cx.listener(move |this, _, w, cx| this.unpay(id.clone(), w, cx))))
            }
            Status::Refunded | Status::Rejected => d.child(set("reopen", Kind::Plain, "Wieder öffnen", Status::Open, cx)),
            Status::Reading => return None,
            s => d
                .child(reject)
                .child(div().flex_1())
                .when(s == Status::Open, |d| {
                    let id = r.id.clone();
                    d.child(button("ask", Kind::Plain, cx).child("Rückfrage").on_click(cx.listener(move |this, _, w, cx| this.compose(Purpose::Question(vec![id.clone()]), false, w, cx))))
                })
                .child(set("check", Kind::Primary, "Geprüft", Status::Checked, cx).tip(if cfg!(target_os = "macos") { "⌘↵" } else { "Strg+Enter" })),
        })
    }

    /// Of the list of trips or people beside the open one.
    pub fn list_width(&self, window: &Window) -> f32 {
        (self.width(window) * 0.36).clamp(300., 400.)
    }

    /// The list, and the sheet with the open receipt above it. What is on the left stays within reach.
    fn receipts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let side = self.side(window);
        let w = self.width(window) - if side > 0. { GAP } else { 0. };
        let d = div().relative().flex().flex_1().min_h_0().w_full().overflow_hidden();
        let (id, leaves) = match (&self.open, &self.leaving) {
            (Some(o), _) => (o.clone(), false),
            (None, Some(l)) => (l.clone(), true),
            _ => return d.child(self.render_list(w, window, cx)),
        };
        let Some(r) = self.state.receipt(&id).cloned() else { return d.child(self.render_list(w, window, cx)) };
        let t = cx.look().clone();
        let width = self.sheet_width(window);
        let full = width >= w;
        // nothing of the list would be seen
        let list = (!full || leaves || cx.reduce_motion()).then(|| self.render_list(w, window, cx));
        let n = self.sheets;
        let sheet = self.sheet(&r, width, window, cx);
        let corner = if side > 0. { PANEL - 1. } else { 0. };
        let dim = div().id("sheet-back").absolute().inset_0().occlude().rounded(px(corner)).bg(t.dim).on_click(cx.listener(|this, _, w, cx| this.open(None, w, cx)));
        let sheet = div()
            .id("sheet")
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(width))
            .occlude()
            .rounded(px(corner))
            .bg(t.surface)
            .when(!full, |d| d.border_l_1().border_color(t.line_strong).shadow(vec![BoxShadow { color: alpha(t.shadow, 0.5), offset: point(px(-6.), px(0.)), blur_radius: px(20.), spread_radius: px(0.), inset: false }]))
            .child(sheet);
        d.children(list).map(|d| {
            if leaves {
                d.child(dim.with_animation(("dim-out", n), Animation::new(SLIDE_OUT), |d, x| d.opacity(1. - x))).child(sheet.with_animation(("sheet-out", n), Animation::new(SLIDE_OUT), move |d, x| d.right(px(-width * x * x))))
            } else {
                d.child(dim.with_animation(("dim-in", n), Animation::new(Duration::from_millis(200)), |d, x| d.opacity(x))).child(sheet.with_animation(("sheet-in", n), Animation::new(Duration::from_millis(260)).with_easing(glide), move |d, x| d.right(px(-width * (1. - x)))))
            }
        })
    }

    /// Bar, picture, fields, and what is done with the receipt.
    fn sheet(&mut self, r: &Receipt, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let beside = !r.files.is_empty() && width - FIELDS >= PICTURE;
        let above = !r.files.is_empty() && !beside;
        let problem = (r.status == Status::Reading && !r.reading.problem.is_empty())
            .then(|| div().flex_shrink_0().px(px(EDGE)).py(px(9.)).bg(t.warn_soft).border_b_1().border_color(t.line).text_color(t.warn).child(r.reading.problem.clone()));
        let fields = div()
            .flex()
            .flex_col()
            .h_full()
            .min_w_0()
            .map(|d| if beside { d.w(px(FIELDS)).flex_shrink_0() } else { d.flex_1() })
            .children(problem)
            .child(
                div()
                    .id(SharedString::from(format!("fields-{}", r.id)))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(above, |d| d.child(div().h(px((f32::from(window.viewport_size().height) * 0.4).max(200.))).flex().flex_col().bg(t.paper).border_b_1().border_color(t.line).child(div().flex_1().min_h_0().child(self.viewer.clone())).children(self.picture_bar(cx))))
                    .child(self.render_fields(r, window, cx)),
            )
            .children(self.fields_foot(r, cx));
        div().flex().flex_col().size_full().child(self.fields_bar(r, cx)).child(
            div().flex().flex_1().min_h_0().when(beside, |d| d.child(div().flex().flex_col().flex_1().min_w_0().h_full().rounded_bl(px(PANEL - 1.)).bg(t.paper).border_r_1().border_color(t.line).child(div().flex_1().min_h_0().child(self.viewer.clone())).children(self.picture_bar(cx)))).child(fields),
        )
    }

    fn render_toast(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let toast = self.toast.as_ref()?;
        let t = cx.look().clone();
        let (bg, fg) = inverse(&t);
        Some(deferred(
            div().absolute().bottom(px(28.)).left(px(self.side_w)).right_0().flex().justify_center().child(
                div()
                    .id("toast")
                    .occlude()
                    .flex()
                    .max_w(px(560.))
                    .min_h(px(40.))
                    .items_center()
                    .gap(px(16.))
                    .px(px(16.))
                    .py(px(9.))
                    .rounded(px(8.))
                    .bg(bg)
                    .text_color(fg)
                    .shadow(vec![BoxShadow { color: t.shadow, offset: point(px(0.), px(6.)), blur_radius: px(20.), spread_radius: px(-4.), inset: false }])
                    .child(toast.text.clone())
                    .when(toast.undo.is_some(), |d| d.child(div().id("undo").strong().cursor_pointer().text_color(if t.dark { t.accent } else { t.primary }).hover(|s| s.underline()).child("Rückgängig").on_click(cx.listener(|this, _, w, cx| this.take_back(w, cx))))),
            ),
        ).with_priority(5))
    }
}

/// Where the window is taken hold of to move it. Nothing that can be clicked may lie in it, or it has to `occlude`.
pub trait Drag: Sized {
    fn drag(self) -> Self;
}

impl Drag for Div {
    fn drag(self) -> Self {
        let d = self.window_control_area(WindowControlArea::Drag);
        // a Mac window is moved and zoomed by the app when it draws the bar itself
        if cfg!(target_os = "macos") {
            d.on_mouse_down(MouseButton::Left, |e, window, _| {
                if e.click_count == 2 { window.titlebar_double_click() } else { window.start_window_move() }
            })
        } else {
            d
        }
    }
}

/// Windows' own buttons, 46 px wide like everywhere. The system asks for what lies under the pointer and takes the
/// first area it finds, which is why everything that can be clicked in the bar has to `occlude`. That way the snap
/// layouts appear above the middle one.
fn caption(maximized: bool, cx: &App) -> impl IntoElement + use<> {
    let t = cx.look().clone();
    let b = |id: &'static str, glyph: char, area: WindowControlArea, close: bool| {
        div()
            .id(id)
            .occlude()
            .flex()
            .h_full()
            .w(px(46.))
            .items_center()
            .justify_center()
            .font_family("Segoe Fluent Icons")
            .text_size(px(10.))
            .text_color(t.ink)
            .window_control_area(area)
            .map(|d| if close { d.hover(|s| s.bg(rgb(0xc42b1c)).text_color(white())) } else { d.hover(|s| s.bg(alpha(t.ink, 0.08))) })
            .child(glyph.to_string())
    };
    div().flex().h_full().flex_shrink_0().child(b("minimize", '\u{E921}', WindowControlArea::Min, false)).child(b("maximize", if maximized { '\u{E923}' } else { '\u{E922}' }, WindowControlArea::Max, false)).child(b("close-window", '\u{E8BB}', WindowControlArea::Close, true))
}

impl Render for Desk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.look().clone();
        let ready = self.state.standing == Standing::Ready;
        let side = self.side(window);
        self.side_w = side;
        div()
            .key_context("Desk")
            .track_focus(&self.focus)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(t.canvas)
            .text_color(t.ink)
            .font_family(theme::FONT)
            .body()
            .on_action(cx.listener(|this, _: &Find, w, cx| {
                this.search.update(cx, |i, cx| {
                    i.focus(w, cx);
                    i.select_all(w, cx);
                })
            }))
            .on_action(cx.listener(|this, _: &Add, w, cx| this.open_add(w, cx)))
            .on_action(cx.listener(|this, _: &Dictate, w, cx| {
                if this.state.dictation && this.compose.is_none() {
                    this.compose(Purpose::New, true, w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &Files, w, cx| this.choose_files(w, cx)))
            .on_action(cx.listener(|this, _: &Paste, w, cx| {
                this.paste(w, cx);
            }))
            .on_action(cx.listener(|this, _: &Cancel, w, cx| this.cancel(w, cx)))
            .on_action(cx.listener(|this, _: &Check, w, cx| this.check(w, cx)))
            .on_action(cx.listener(|this, _: &TakeBack, w, cx| this.take_back(w, cx)))
            .on_action(cx.listener(|this, _: &Remove, w, cx| {
                let ids = this.chosen_receipts();
                this.remove(ids, w, cx);
            }))
            .on_action(cx.listener(|this, _: &All, _, cx| {
                this.list.picked = this.listed().into_iter().collect();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Up, w, cx| this.step(-1, false, w, cx)))
            .on_action(cx.listener(|this, _: &Down, w, cx| this.step(1, false, w, cx)))
            .on_action(cx.listener(|this, _: &UpMore, w, cx| this.step(-1, true, w, cx)))
            .on_action(cx.listener(|this, _: &DownMore, w, cx| this.step(1, true, w, cx)))
            .on_action(cx.listener(|this, _: &PageUp, w, cx| this.step(-10, false, w, cx)))
            .on_action(cx.listener(|this, _: &PageDown, w, cx| this.step(10, false, w, cx)))
            .on_action(cx.listener(|this, _: &First, w, cx| this.step(-1_000_000, false, w, cx)))
            .on_action(cx.listener(|this, _: &Last, w, cx| this.step(1_000_000, false, w, cx)))
            .on_action(cx.listener(|this, _: &Enter, w, cx| {
                // the receipt, and once it is open its fields
                if let (None, Some(id)) = (&this.open, this.list.at.clone()) {
                    this.list.picked.clear();
                    this.open(Some(id), w, cx);
                } else if let Some(i) = this.open_receipt().and(this.form.inputs.get(&groschen_model::Field::Gross)).cloned() {
                    i.update(cx, |i, cx| i.focus(w, cx));
                } else {
                    this.step(0, false, w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextPage, _, cx| this.viewer.update(cx, |v, cx| v.go(v.at + 1, cx))))
            .on_action(cx.listener(|this, _: &PreviousPage, _, cx| this.viewer.update(cx, |v, cx| v.go(v.at.saturating_sub(1), cx))))
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<ExternalPaths>, w, cx| this.hover_files(Some(e.event.position.x.into()), w, cx)))
            .on_drop(cx.listener(|this, p: &ExternalPaths, w, cx| {
                let files = p.paths().iter().cloned().map(groschen_intake::Incoming::Path).collect();
                this.drop_files(w.mouse_position().x.into(), files, w, cx);
            }))
            .when(side == 0., |d| d.child(self.title_bar(window, cx)))
            .child({
                let page = match self.page {
                    _ if !ready => self.render_connect(window, cx),
                    Page::Receipts => self.receipts(window, cx),
                    Page::Trips => self.render_trips(window, cx),
                    Page::Payouts => self.render_payouts(window, cx),
                    Page::People => self.render_people(window, cx),
                    Page::Lists => self.render_lists(window, cx),
                    Page::Settings => self.render_settings(cx),
                };
                let page = div().flex().flex_col().flex_1().min_w_0().min_h_0().w_full().bg(t.surface).child(page);
                div().flex().flex_1().min_h_0().w_full().map(|d| {
                    if side > 0. {
                        d.child(self.sidebar(window, cx)).child(div().flex().flex_col().flex_1().min_w_0().h_full().child(self.strip(window, cx)).child(div().flex().flex_1().min_h_0().pr(px(GAP)).pb(px(GAP)).child(page.h_full().rounded(px(PANEL)).border_1().border_color(t.line).overflow_hidden())))
                    } else {
                        d.child(page.border_t_1().border_color(t.line))
                    }
                })
            })
            .children(self.render_compose(window, cx))
            .children(self.render_export(window, cx))
            .children(self.render_dialog(window, cx))
            .children(self.render_hover(window, cx))
            .children(self.render_popup(window, cx))
            .children(self.render_toast(cx))
    }
}
