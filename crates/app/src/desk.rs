//! The window: the bar on the left, the strip above, the panel with the page, and what floats above them.

use crate::fields::Form;
use crate::list::ListState;
use crate::picture::Viewer;
use crate::compose::Purpose;
use crate::popup::{Choice, Popup};
use crate::prefs::Prefs;
use crate::theme::{self, BAR, EDGE, HEAD, Look as _, RAIL, SIDE, Type as _, alpha, glide};
use crate::ui::*;
use chrono::NaiveDate;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::{Client, Standing, State};
use groschen_model::{Action, Receipt, Status, overview, payout};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

actions!(desk, [Find, Add, Dictate, Files, Paste, Cancel, Remove, Check, TakeBack, All, Up, Down, UpMore, DownMore, PageUp, PageDown, First, Last, NextPage, PreviousPage, Enter, Palette, Skip, Ask, TurnDown, Fold]);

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
        KeyBinding::new(main_key!("k"), Palette, Some("Desk")),
        KeyBinding::new(main_key!("b"), Fold, Some("Desk")),
        KeyBinding::new("enter", Check, Some("Review && !Input")),
        KeyBinding::new("right", Skip, Some("Review && !Input")),
        KeyBinding::new("r", Ask, Some("Review && !Input")),
        KeyBinding::new("a", TurnDown, Some("Review && !Input")),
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
/// How long the bar on the left takes to fold.
pub const FOLD: Duration = Duration::from_millis(230);

/// What the window shows below its title bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Receipts,
    /// What there is to do and what was spent.
    Home,
    /// Questions to the AI.
    Ask,
    /// One receipt after the other, for admins.
    Review,
    Trips,
    Payouts,
    /// For admins.
    MonthEnd,
    People,
    Lists,
    Rates,
    Settings,
}

impl Page {
    pub fn name(self) -> &'static str {
        match self {
            Page::Home => "Übersicht",
            Page::Ask => "Fragen",
            Page::Review => "Prüfen",
            Page::Receipts => "Belege",
            Page::Trips => "Reisen",
            Page::Payouts => "Auszahlen",
            Page::MonthEnd => "Monatsabschluss",
            Page::People => "Personen",
            Page::Lists => "Listen",
            Page::Rates => "Spesensätze",
            Page::Settings => "Einstellungen",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Page::Home => "house",
            Page::Ask => "chat-circle",
            Page::Review => "checks",
            Page::Receipts => "receipt",
            Page::Trips => "suitcase-rolling",
            Page::Payouts => "hand-coins",
            Page::MonthEnd => "calendar-check",
            Page::People => "users",
            Page::Lists => "tag",
            Page::Rates => "globe",
            Page::Settings => "gear",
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
    pub leaving: Option<String>,
    pub form: Form,
    pub page: Page,
    pub trips: crate::trips::TripForm,
    pub payouts: crate::payouts::Payouts,
    pub ask: crate::ask::Ask,
    pub month_end: crate::month_end::MonthEnd,
    /// Admins: whose the next new receipt is, if not their own. Only while one is being added.
    pub adding_for: Option<String>,
    pub people: crate::people::People,
    pub lists: crate::lists::ListsPage,
    pub rates: crate::rates::RatesPage,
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
    /// Counts how often the bar was folded or opened, and whether it is just moving.
    pub folds: usize,
    pub folding: bool,
    /// What the window showed last, and how often that has changed: each page comes in once.
    shown: String,
    turns: usize,
    pub home: crate::home::Home,
    pub review: Option<crate::review::Review>,
    pub palette: Option<crate::palette::Palette>,
    /// Receipts that have just moved on, whose coins turn over: where they were before, and when.
    pub moved: HashMap<String, Instant>,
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
            let used = me.update(cx, |this, cx| this.popup_key(&e.keystroke, window, cx) || this.palette_key(&e.keystroke, window, cx)).unwrap_or(false);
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
        // whoever starts the app has not shown yet who they are, unless they did so a few days ago
        if !client.is_demo() && !prefs.is_trusted(chrono::Utc::now().timestamp()) {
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
            ask: crate::ask::Ask::new(window, cx),
            month_end: Default::default(),
            adding_for: None,
            people: crate::people::People::new(window, cx),
            lists: Default::default(),
            rates: crate::rates::RatesPage::new(window, cx),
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
            folds: 0,
            folding: false,
            shown: String::new(),
            turns: 0,
            home: Default::default(),
            review: None,
            palette: None,
            moved: HashMap::new(),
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

    /// The client's state now, and which receipts stand elsewhere than before.
    fn take_state(&mut self) {
        let old = std::mem::replace(&mut self.state, self.client.state());
        let now = Instant::now();
        self.moved.retain(|_, at| now.duration_since(*at) < crate::coin::TURN);
        for r in &self.state.receipts {
            if old.receipt(&r.id).is_some_and(|o| o.status != r.status) {
                self.moved.insert(r.id.clone(), now);
            }
        }
    }

    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.posed {
            return;
        }
        let before = self.state.standing;
        self.take_state();
        self.note_number();
        // what had the keyboard is gone with the page it was on
        if before != self.state.standing {
            window.focus(&self.focus, cx);
            self.page = self.start_page();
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
        self.go_on_reviewing(window, cx);
        if self.page == Page::Settings {
            self.retry_settings(cx);
        }
        // somebody is an admin no longer
        if !self.pages().contains(&self.page) && self.page != Page::Settings && !(self.page == Page::Review && self.state.me.admin) {
            self.go(Page::Receipts, window, cx);
        }
        cx.notify();
    }

    /// How wide the bar with the pages is: there is none in a narrow window and before anything is connected.
    pub fn side(&self, window: &Window) -> f32 {
        if self.state.standing == Standing::Ready && f32::from(window.viewport_size().width) >= SIDE_FROM { if self.prefs.folded { RAIL } else { SIDE } } else { 0. }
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
        let w = self.width(window);
        if self.open_receipt().is_some_and(|r| r.files.is_empty()) {
            return if w < SHEET { w } else { 560. };
        }
        // a large window gives the picture more room
        if w < SHEET + 40. { w } else { (w * 0.7).clamp(SHEET, 1120.) }
    }

    /// Where the app begins.
    pub fn start_page(&self) -> Page {
        if self.prefs.start_receipts { Page::Receipts } else { Page::Home }
    }

    pub fn pages(&self) -> Vec<Page> {
        let mut p = vec![Page::Home];
        p.extend(self.state.ai.then_some(Page::Ask));
        p.extend([Page::Receipts, Page::Trips]);
        if self.state.me.admin {
            // who sees only their own receipts would pay only themselves
            if self.state.all {
                p.extend([Page::Payouts, Page::MonthEnd]);
            }
            p.extend([Page::People, Page::Lists, Page::Rates]);
        }
        p
    }

    /// What is typed somewhere but not taken yet.
    pub fn take_everything(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        if all && !self.client.is_demo() && !self.prefs.is_trusted(self.now()) {
            return self.ask_presence("Alle Belege zeigen", |this, _, _| {
                this.prefs.confirmed = Some(this.now());
                this.prefs.save();
                this.client.show_all(true)
            }, window, cx);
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
            this.prefs.confirmed = None;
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
        if self.page == Page::Review && page != Page::Review {
            self.leave_review(window, cx);
        }
        if page == Page::Settings && self.page != Page::Settings {
            self.settings.back = if self.page == Page::Review { Page::Home } else { self.page };
        }
        self.page = page;
        match page {
            Page::People => self.load_people(window, cx),
            Page::Lists => self.fill_lists(true, window, cx),
            Page::Settings => self.load_settings(cx),
            Page::Payouts => self.choose_payout_if_gone(window),
            _ => {}
        }
        if page == Page::Trips && self.open_trip().is_none() && !self.is_narrow(window) {
            let first = self.state.trips.iter().filter(|t| t.deleted.is_none()).max_by_key(|t| t.start).map(|t| t.id.clone());
            self.show_trip(first, window, cx);
        }
        window.focus(if page == Page::Receipts { &self.list_focus } else { &self.focus }, cx);
        if page == Page::Ask {
            self.load_model(cx);
            self.show_chat(self.ask.open.clone(), cx);
        }
        cx.notify();
    }

    /// Folds the bar on the left down to its icons, or opens it.
    pub fn fold(&mut self, cx: &mut Context<Self>) {
        self.prefs.folded ^= true;
        self.prefs.save();
        self.folds += 1;
        self.folding = true;
        let n = self.folds;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FOLD).await;
            this.update(cx, |this, cx| {
                if this.folds == n {
                    this.folding = false;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// What is seen below the strip: another word means that something else has to come in.
    fn place_shown(&self) -> String {
        match self.page {
            Page::Receipts => format!("receipts {:?}", self.list.place),
            Page::Settings => format!("settings {:?}", self.settings.part),
            p => p.name().into(),
        }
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

    pub fn set_theme(&mut self, choice: theme::Choice, window: &mut Window, cx: &mut Context<Self>) {
        self.prefs.theme = choice;
        self.prefs.save();
        self.apply_theme(window, cx);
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
        self.take_state();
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
        // of several only those that may go; a single one is tried, and the answer says why it stays
        let several = ids.len();
        let may = |id: &String| several == 1 || self.state.receipt(id).is_some_and(|r| self.state.may_delete(r));
        let ids: Vec<String> = ids.iter().filter(|id| may(id)).cloned().collect();
        let gone: Vec<String> = ids.into_iter().filter(|id| self.act(Action::Delete { receipt: id.clone() }, cx)).collect();
        if gone.is_empty() {
            if several > 1 {
                self.say("Davon lässt sich nichts löschen.", cx);
            }
            return;
        }
        self.list.picked.clear();
        if self.open.as_ref().is_some_and(|o| gone.contains(o)) {
            self.open(next, window, cx);
        } else if self.list.at.is_none() {
            self.list.at = next;
        }
        let text = match gone.len() {
            n if n < several => format!("{n} von {several} Belegen gelöscht"),
            1 => "Beleg gelöscht".into(),
            n => format!("{n} Belege gelöscht"),
        };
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
        if self.page == Page::Review {
            return self.go_on_reviewing(window, cx);
        }
        if done > 1 {
            self.toast(format!("{done} Belege geprüft"), None, cx);
        }
        // one after the other, without the mouse
        if single && done == 1 && self.prefs.go_on && let Some(n) = next {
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
        if self.state.may_delete(&r) {
            c.push(Choice::new("delete", "Löschen").icon("trash").detail("Entf").danger().line());
        }
        if self.state.ai {
            c.insert(0, Choice::new("ask", "Dazu fragen").icon("chat-circle"));
        }
        let id = r.id.clone();
        self.choose(
            "more",
            c,
            "",
            false,
            move |this, v, w, cx| match v {
                "ask" => this.ask_about(id.clone(), w, cx),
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
        if self.page == Page::Home {
            return;
        }
        if self.page == Page::Review {
            return if self.form.typing(window, cx) { window.focus(&self.focus, cx) } else { self.go(Page::Home, window, cx) };
        }
        if self.page != Page::Receipts {
            let one = self.is_narrow(window);
            if self.page == Page::Ask && self.stop_naming(window, cx) {
                return;
            }
            if self.page == Page::Ask && self.ask.has_keyboard(window, cx) {
                // first out of the field, and only then from the page
                return window.focus(&self.focus, cx);
            }
            if self.page == Page::Lists && self.undo_list(window, cx) || self.page == Page::People && self.undo_name(window, cx) {
                window.focus(&self.focus, cx);
            } else if self.page == Page::Rates && self.close_rate(window, cx) {
                cx.notify();
            } else if one && self.page == Page::Trips && self.trips.open.is_some() {
                self.show_trip(None, window, cx);
            } else if one && self.page == Page::Payouts && self.payouts.open.is_some() {
                self.choose_payout(None, cx);
            } else if one && self.page == Page::People && self.leave_person(window, cx) {
                cx.notify();
            } else if self.page == Page::Settings {
                self.go(self.settings.back, window, cx);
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

    /// The name of a page and what can be done there. A narrow window has the name in its bar.
    pub fn page_head(&self, name: impl Into<SharedString>, below: impl Into<SharedString>, cx: &App) -> Div {
        let (name, below) = (name.into(), below.into());
        let t = cx.look();
        div().flex().h(px(HEAD)).flex_shrink_0().items_center().gap(px(8.)).px(px(EDGE)).child(div().flex_1().min_w_0().child(div().headline().truncate().child(name)).when(!below.is_empty(), |d| d.child(div().text_size(px(13.)).text_color(t.muted).truncate().child(below))))
    }

    /// Below the picture, at the height of what is done with the receipt.
    pub fn picture_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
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
        let w = self.width(window);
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
        let dim = div().id("sheet-back").absolute().inset_0().occlude().bg(t.dim).on_click(cx.listener(|this, _, w, cx| this.open(None, w, cx)));
        let sheet = div()
            .id("sheet")
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(width))
            .occlude()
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
    pub fn sheet(&mut self, r: &Receipt, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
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
            .children(if self.page == Page::Review { Some(self.review_foot(cx)) } else { self.fields_foot(r, cx) });
        div().flex().flex_col().size_full().child(if self.page == Page::Review { self.review_bar(r, cx) } else { self.fields_bar(r, cx) }).child(
            div().flex().flex_1().min_h_0().when(beside, |d| d.child(div().flex().flex_col().flex_1().min_w_0().h_full().bg(t.paper).border_r_1().border_color(t.line).child(div().flex_1().min_h_0().child(self.viewer.clone())).children(self.picture_bar(cx)))).child(fields),
        )
    }

    fn render_toast(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let toast = self.toast.as_ref()?;
        let t = cx.look().clone();
        let (bg, fg) = inverse(&t);
        Some(deferred(
            div().absolute().bottom(px(28.)).left(px(self.side_w)).right_0().flex().justify_center().child(enter(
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
                ("toast-in", toast.seq as usize), 200, 12.,
            )),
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

impl Render for Desk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.look().clone();
        let ready = self.state.standing == Standing::Ready;
        let side = self.side(window);
        self.side_w = side;
        let shown = if ready { self.place_shown() } else { String::new() };
        if shown != self.shown {
            self.shown = shown;
            self.turns += 1;
        }
        div()
            .key_context(if self.page == Page::Review && self.focus.is_focused(window) { "Desk Review" } else { "Desk" })
            .track_focus(&self.focus)
            .relative()
            .flex()
            .size_full()
            .bg(t.surface)
            .text_color(t.ink)
            .font_family(theme::FONT)
            .body()
            .on_action(cx.listener(|this, _: &Palette, w, cx| this.open_palette(w, cx)))
            .on_action(cx.listener(|this, _: &Fold, _, cx| {
                if this.side_w > 0. {
                    this.fold(cx)
                }
            }))
            .on_action(cx.listener(|this, _: &Skip, w, cx| this.skip_receipt(w, cx)))
            .on_action(cx.listener(|this, _: &Ask, w, cx| this.ask_back(w, cx)))
            .on_action(cx.listener(|this, _: &TurnDown, w, cx| this.turn_down(w, cx)))
            .on_action(cx.listener(|this, _: &Find, w, cx| {
                // the field stands above the receipts
                if this.page != Page::Receipts {
                    this.go(Page::Receipts, w, cx);
                }
                this.open(None, w, cx);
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
            .when(side > 0., |d| d.child(self.sidebar(window, cx)))
            .child({
                let page = match self.page {
                    _ if !ready => self.render_connect(window, cx),
                    Page::Home => self.render_home(window, cx),
                    Page::Review => self.render_review(window, cx),
                    Page::Receipts => self.receipts(window, cx),
                    Page::Trips => self.render_trips(window, cx),
                    Page::Payouts => self.render_payouts(window, cx),
                    Page::Ask => self.render_ask(window, cx),
                    Page::MonthEnd => self.render_month_end(window, cx),
                    Page::People => self.render_people(window, cx),
                    Page::Lists => self.render_lists(window, cx),
                    Page::Rates => self.render_rates(window, cx),
                    Page::Settings => self.render_settings(window, cx),
                };
                let page = enter(div().flex().flex_col().flex_1().min_w_0().min_h_0().w_full().child(page), ("page", self.turns), 220, 8.);
                let page = div().flex().flex_col().flex_1().min_w_0().min_h_0().w_full().child(page);
                div().flex().flex_col().flex_1().min_w_0().h_full().map(|d| if side > 0. { d.child(self.header(window, cx)).child(page) } else { d.child(self.title_bar(window, cx)).child(page.border_t_1().border_color(t.line)) })
            })
            .children(self.render_compose(window, cx))
            .children(self.render_export(window, cx))
            .children(self.render_dialog(window, cx))
            .children(self.render_hover(window, cx))
            .children(self.render_palette(window, cx))
            .children(self.render_popup(window, cx))
            .children(self.render_toast(cx))
    }
}
