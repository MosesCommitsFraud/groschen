//! The window: title bar, list, picture and fields, and what floats above them.

use crate::fields::Form;
use crate::list::ListState;
use crate::picture::Viewer;
use crate::compose::Purpose;
use crate::popup::{Choice, Popup};
use crate::prefs::Prefs;
use crate::theme::{self, BAR, CAPTION, CONTROL, EDGE, Look as _, RADIUS, SIDE, TITLE_BAR, Type as _, alpha};
use crate::ui::*;
use chrono::NaiveDate;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::{Client, Standing, State};
use groschen_model::{Action, Receipt, Status, overview};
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

/// A short message at the bottom, perhaps with a way back.
pub struct Toast {
    pub text: String,
    pub undo: Option<Vec<Action>>,
    seq: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum Edge {
    List,
    Fields,
}

/// How many panes fit side by side.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Room {
    /// List, or the open receipt.
    One,
    /// List and receipt, the picture above the fields.
    Two,
    Three,
}

/// From this width of the window on the pages stand beside it: list and receipt still fit next to them.
const SIDE_FROM: f32 = 860.;
/// From this width of a page on the picture has its own pane; a laptop with 1280 points gets it.
const THREE_FROM: f32 = 1040.;
/// What the picture keeps when the list is wide.
const PICTURE: f32 = 420.;

pub fn room(width: f32) -> Room {
    match width {
        w if w < 760. => Room::One,
        w if w < 1120. => Room::Two,
        _ => Room::Three,
    }
}

/// What the window shows below its title bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Receipts,
    Trips,
    People,
    Lists,
    Settings,
}

impl Page {
    fn icon(self) -> &'static str {
        match self {
            Page::Receipts => "receipt",
            Page::Trips => "suitcase-rolling",
            Page::People => "user",
            Page::Lists => "tag",
            Page::Settings => "gear",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Page::Receipts => "Belege",
            Page::Trips => "Reisen",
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
    /// The receipt shown beside the list.
    pub open: Option<String>,
    pub form: Form,
    pub page: Page,
    pub trips: crate::trips::TripForm,
    pub people: crate::people::People,
    pub lists: crate::lists::ListsPage,
    pub settings: crate::settings::Settings,
    pub viewer: Entity<Viewer>,
    pub popup: Option<Popup>,
    pub toast: Option<Toast>,
    toasts: u64,
    /// Where elements that something opens under were drawn last.
    pub anchors: Rc<RefCell<HashMap<SharedString, Bounds<Pixels>>>>,
    resizing: Option<Edge>,
    /// Files held over the window.
    pub hover: Option<crate::add::Hover>,
    /// Files being read and converted.
    pub preparing: usize,
    /// Room the bar at the top right leaves for the buttons of the window.
    pub cap: f32,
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
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Suchen"));
        let mut subs = vec![cx.subscribe(&search, |this, i, e: &InputEvent, cx| match e {
            InputEvent::Change => {
                this.list.filter.search = i.read(cx).value().to_string();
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
        list.by = overview::GroupBy::ALL.get(prefs.group).copied().unwrap_or_default();
        let mut this = Self {
            state: client.state(),
            clock,
            focus: cx.focus_handle(),
            list_focus: cx.focus_handle().tab_stop(true),
            list,
            search,
            open: None,
            form: Form::new(window, cx),
            page: Page::default(),
            trips: crate::trips::TripForm::new(window, cx),
            people: crate::people::People::new(window, cx),
            lists: Default::default(),
            settings: Default::default(),
            viewer: cx.new(|_| Viewer::new(client.clone())),
            popup: None,
            toast: None,
            toasts: 0,
            anchors: Default::default(),
            resizing: None,
            hover: None,
            compose: None,
            dialog: None,
            export: None,
            update: Default::default(),
            asking: false,
            preparing: 0,
            cap: 0.,
            side_w: 0.,
            connect: crate::connect::Connect::new(window, cx),
            client,
            prefs,
            posed: false,
            _subs: subs,
        };
        this.arrange(cx);
        if this.room(window) != Room::One
            && let Some(first) = this.listed().first()
        {
            this.open(Some(first.clone()), window, cx);
        }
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

    /// The width that is left for a page.
    pub fn width(&self, window: &Window) -> f32 {
        f32::from(window.viewport_size().width) - self.side(window)
    }

    /// Where the button that closes what is open goes: on the right, or on the left where the buttons of the window
    /// lie on the same bar, so that the two crosses do not stand side by side.
    pub fn ends<T>(&self, close: T) -> (Option<T>, Option<T>) {
        if self.cap > 0. { (Some(close), None) } else { (None, Some(close)) }
    }

    pub fn room(&self, window: &Window) -> Room {
        let w = self.width(window);
        match self.side(window) {
            // the pages only stand beside what has room for two
            s if s > 0. => if w < THREE_FROM { Room::Two } else { Room::Three },
            _ => room(w),
        }
    }

    fn pages(&self) -> Vec<Page> {
        let mut p = vec![Page::Receipts, Page::Trips];
        if self.state.me.admin {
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
            _ => {}
        }
        if page == Page::Trips && self.open_trip().is_none() && self.room(window) != Room::One {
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
        self.open = id;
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
        let next = self.open.as_ref().and_then(|o| { let all = self.listed(); all.iter().position(|i| i == o).and_then(|i| all.get(i + 1).cloned()) });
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
            self.open(Some(n), window, cx);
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
            let one = self.room(window) == Room::One;
            if self.page == Page::Lists && self.undo_list(window, cx) || self.page == Page::People && self.undo_name(window, cx) {
                window.focus(&self.focus, cx);
            } else if one && self.page == Page::Trips && self.trips.open.is_some() {
                self.show_trip(None, window, cx);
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
        if self.form.typing(window, cx) {
            window.focus(&self.list_focus, cx);
        } else if !self.list.filter.search.is_empty() {
            self.clear_search(window, cx);
            window.focus(&self.list_focus, cx);
        } else if !self.list.picked.is_empty() {
            self.list.picked.clear();
        } else if self.list_focus.contains_focused(window, cx) && self.open.is_some() && !self.search.read(cx).focus_handle(cx).is_focused(window) {
            self.open(None, window, cx);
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
        let first = undo.first().map(|a| a.target().to_string());
        for a in undo {
            self.act(a, cx);
        }
        if let Some(f) = first {
            self.open(Some(f.clone()), window, cx);
            self.reveal(&f);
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

    /// The bar of a window that is too narrow for the pages beside it, or not connected yet.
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
            .bg(t.canvas)
            .border_b_1()
            .border_color(t.line)
            .drag()
            .pl(px(if mac && !window.is_fullscreen() { 84. } else { EDGE }))
            .when(!mac, |d| d.child(img("app/icon-small.svg").size(px(18.)).flex_shrink_0()).when(!ready, |d| d.child(div().strong().child("Groschen"))))
            .when(ready, |d| d.child(button("pages", Kind::Quiet, cx).occlude().relative().text_color(t.ink).child(self.anchor("pages")).child(self.page.name()).child(icon("caret-down").size(px(12.)).text_color(t.muted)).on_click(cx.listener(|this, _, w, cx| this.open_pages(w, cx)))))
            .child(div().flex_1().h_full())
            .children(self.notices(true, cx))
            .when(ready && self.state.dictation, |d| d.child(icon_button("dictate-new", "microphone", if mac { "Beleg diktieren (⌘D)" } else { "Beleg diktieren (Strg+D)" }, cx).occlude().on_click(cx.listener(|this, _, w, cx| this.compose(Purpose::New, true, w, cx)))))
            .when(ready, |d| d.child(button("add", Kind::Primary, cx).relative().child(self.anchor("add")).occlude().w(px(CONTROL)).px_0().child(icon("plus").size(px(14.))).tip(if mac { "Beleg hinzufügen (⌘N)" } else { "Beleg hinzufügen (Strg+N)" }).on_click(cx.listener(|this, _, w, cx| this.open_add(w, cx)))))
            .child(div().w(px(if mac { EDGE - 8. } else { 4. })).flex_shrink_0())
            .when(!mac, |d| d.child(caption(window.is_maximized(), cx)))
    }

    /// The pages, and what can be done from all of them.
    fn sidebar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let mac = cfg!(target_os = "macos");
        let everybody = self.state.me.admin && matches!(self.page, Page::Receipts | Page::Trips);
        let waiting = self.waiting();
        let name = if self.state.company.is_empty() { "Groschen".to_string() } else { self.state.company.clone() };
        let item = |i: usize, page: Page, this: &Self, cx: &mut Context<Self>| {
            let on = this.page == page;
            div()
                .id(("page", i))
                .flex()
                .h(px(CONTROL))
                .flex_shrink_0()
                .items_center()
                .gap(px(9.))
                .px(px(8.))
                .rounded(px(RADIUS))
                .border_1()
                .border_color(transparent_black())
                .cursor_pointer()
                .tab_index(0)
                .role(Role::Tab)
                .focus_visible(|s| s.border_color(t.accent))
                .map(|d| if on { d.bg(t.field_hover).text_color(t.ink).strong() } else { d.text_color(t.muted).hover(|s| s.bg(t.field).text_color(t.ink)) })
                .child(icon(page.icon()))
                .child(div().flex_1().min_w_0().truncate().child(page.name()))
                .when(page == Page::People && waiting > 0, |d| d.child(div().px(px(6.)).rounded(px(8.)).bg(t.warn_soft).text_color(t.warn).small().digits().child(waiting.to_string())))
                .on_click(cx.listener(move |this, _, w, cx| this.go(page, w, cx)))
        };
        let pages: Vec<_> = self.pages().into_iter().enumerate().map(|(i, p)| item(i, p, self, cx)).collect();
        let me = cx.entity();
        div()
            .flex()
            .flex_col()
            .w(px(SIDE))
            .h_full()
            .flex_shrink_0()
            .bg(t.canvas)
            .border_r_1()
            .border_color(t.line)
            .child(
                div()
                    .flex()
                    .h(px(BAR))
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(if mac && !window.is_fullscreen() { 84. } else { EDGE + 4. }))
                    .pr(px(EDGE))
                    .drag()
                    .when(!mac, |d| d.child(img("app/icon-small.svg").size(px(18.)).flex_shrink_0()))
                    .child(div().flex_1().min_w_0().truncate().strong().child(name)),
            )
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .px(px(12.))
                    .pt(px(2.))
                    .pb(px(12.))
                    .child(
                        button("add", Kind::Plain, cx)
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .justify_start()
                            .px(px(8.))
                            .gap(px(9.))
                            .child(self.anchor("add"))
                            .child(icon("plus").text_color(t.muted))
                            .child(div().flex_1().min_w_0().truncate().child("Neuer Beleg"))
                            .child(div().small().font_weight(FontWeight::NORMAL).text_color(t.faint).child(if mac { "⌘N" } else { "Strg N" }))
                            .on_click(cx.listener(|this, _, w, cx| this.open_add(w, cx))),
                    )
                    .when(self.state.dictation, |d| d.child(icon_button("dictate-new", "microphone", if mac { "Beleg diktieren (⌘D)" } else { "Beleg diktieren (Strg+D)" }, cx).on_click(cx.listener(|this, _, w, cx| this.compose(Purpose::New, true, w, cx))))),
            )
            .child(div().flex().flex_col().gap(px(1.)).px(px(12.)).children(pages))
            .when(everybody, |d| d.child(div().px(px(12.)).pt(px(16.)).child(segments("everybody", &["Meine", "Alle"], self.state.all as usize, move |i, w, cx| me.update(cx, |this, cx| this.switch_all(i == 1, w, cx)), cx).w_full())))
            .child(div().flex_1().min_h_0())
            .child(div().flex().flex_col().gap(px(1.)).px(px(12.)).pb(px(12.)).children(self.notices(false, cx)).child(item(9, Page::Settings, self, cx)))
    }

    /// The name of a page that has no bar of its own, where the window is moved.
    fn page_bar(&self, cx: &App) -> Div {
        let t = cx.look();
        div().flex().h(px(BAR)).flex_shrink_0().items_center().pl(px(EDGE)).pr(px(EDGE + self.cap)).border_b_1().border_color(t.line).child(div().strong().child(self.page.name())).child(div().flex_1().h_full().drag())
    }

    /// All pages in one menu, where there is no room for them side by side.
    fn open_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.waiting();
        let mut pages = self.pages();
        pages.push(Page::Settings);
        let mut c: Vec<Choice> = pages.iter().map(|p| Choice::new(p.name(), p.name()).detail(if *p == Page::People && n > 0 { format!("{n} neu") } else { String::new() })).collect();
        if self.state.me.admin && matches!(self.page, Page::Receipts | Page::Trips) {
            c.push(Choice::new("switch", if self.state.all { "Nur meine zeigen" } else { "Alle Personen zeigen" }).line());
        }
        self.choose("pages", c, self.page.name(), false, move |this, v, w, cx| match pages.iter().find(|p| p.name() == v) {
            Some(p) => this.go(*p, w, cx),
            None => this.switch_all(!this.state.all, w, cx),
        }, window, cx);
    }

    /// `top`: it is the first thing below the edge of the window, and the window is moved by it.
    fn picture_bar(&self, top: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let v = self.viewer.read(cx);
        let (at, n) = (v.at, v.pages.len());
        let (name, shows, fit) = (v.page().map(|p| p.name.clone()).unwrap_or_default(), v.page().is_some_and(|p| p.picture.is_some()), v.is_fit());
        let tool = |id: &'static str, name: &str, tip: &'static str, f: fn(&mut Viewer, &mut Context<Viewer>), cx: &mut Context<Self>| {
            let v = self.viewer.clone();
            icon_button(id, name, tip, cx).on_click(move |_, _, cx| v.update(cx, f))
        };
        div()
            .flex()
            .h(px(BAR))
            .flex_shrink_0()
            .items_center()
            .gap(px(2.))
            .pl(px(EDGE))
            .pr(px(EDGE - 7.))
            .bg(t.canvas)
            .border_b_1()
            .border_color(t.line)
            .child(div().flex_1().min_w_0().h_full().flex().items_center().drag_if(top && self.side_w > 0.).child(div().min_w_0().truncate().text_color(t.muted).child(name)))
            .when(n > 1, |d| {
                d.child(disabled(tool("page-back", "caret-left", "Vorige Seite", |v, cx| v.go(v.at.saturating_sub(1), cx), cx), at == 0))
                    .child(div().digits().text_color(t.muted).child(format!("{} / {n}", at + 1)))
                    .child(disabled(tool("page-on", "caret-right", "Nächste Seite", |v, cx| v.go(v.at + 1, cx), cx), at + 1 >= n))
            })
            .when(shows, |d| {
                d.child(tool("smaller", "magnifying-glass-minus", "Kleiner", |v, cx| v.zoom_by(0.8, point(0., 0.), cx), cx))
                    .child(tool("larger", "magnifying-glass-plus", "Größer", |v, cx| v.zoom_by(1.25, point(0., 0.), cx), cx))
                    .child(disabled(tool("fit", "arrows-in", "Einpassen", |v, cx| v.fit(cx), cx), fit))
                    .child(tool("turn", "arrow-clockwise", "Drehen", |v, cx| v.turn(cx), cx))
            })
            .when(n > 0, |d| {
                d.child(icon_button("save-file", "download-simple", "Original speichern", cx).on_click(cx.listener(|this, _, w, cx| this.save_original(w, cx))))
                    .child(icon_button("open-file", "arrow-square-out", "Mit dem Standardprogramm öffnen", cx).on_click(cx.listener(|this, _, w, cx| this.open_original(w, cx))))
            })
    }

    /// What is done with a receipt once it is filled in.
    fn fields_foot(&self, r: &Receipt, cx: &mut Context<Self>) -> Option<Div> {
        let t = cx.look().clone();
        let d = div().flex().h(px(BAR)).flex_shrink_0().items_center().gap(px(8.)).px(px(EDGE)).border_t_1().border_color(t.line);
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
        Some(match r.status {
            Status::Checked => d.child(set("refund", Kind::Primary, "Erstattet", Status::Refunded, cx)).child(set("reopen", Kind::Plain, "Wieder öffnen", Status::Open, cx)),
            Status::Refunded => d.child(set("reopen", Kind::Plain, "Wieder öffnen", Status::Open, cx)),
            Status::Reading => return None,
            s => d.child(set("check", Kind::Primary, "Geprüft", Status::Checked, cx).tip(if cfg!(target_os = "macos") { "⌘↵" } else { "Strg+Enter" })).when(s == Status::Open, |d| {
                let id = r.id.clone();
                d.child(button("ask", Kind::Plain, cx).child("Rückfrage").on_click(cx.listener(move |this, _, w, cx| this.compose(Purpose::Question(vec![id.clone()]), false, w, cx))))
            }),
        })
    }

    fn divider(&self, edge: Edge, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.look().clone();
        let on = self.resizing == Some(edge);
        // wider to grab than to see
        div().relative().w(px(1.)).h_full().flex_shrink_0().bg(if on { t.accent } else { t.line }).child(
            div().id(if edge == Edge::List { "edge-list" } else { "edge-fields" }).absolute().top_0().bottom_0().left(px(-3.)).w(px(7.)).cursor_col_resize().on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                this.resizing = Some(edge);
                cx.stop_propagation();
                cx.notify();
            })),
        )
    }

    /// Of the list beside an open receipt.
    pub fn list_width(&self, window: &Window) -> f32 {
        let w = self.width(window);
        let wide = self.prefs.list_width.clamp(300., (w * 0.45).max(300.));
        // beside a picture the list gives way first
        let picture = self.page == Page::Receipts && self.open_receipt().is_some() && self.room(window) == Room::Three;
        if picture { wide.min((w - self.fields_width(window) - PICTURE).max(300.)) } else { wide }
    }

    fn fields_width(&self, window: &Window) -> f32 {
        self.prefs.fields_width.clamp(340., 560.).min((self.width(window) - 300. - 340.).max(340.))
    }

    fn panes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let w = self.width(window);
        let room = self.room(window);
        let d = div().flex().flex_1().min_h_0().w_full();
        let Some(r) = self.open_receipt().cloned() else { return d.child(self.render_list(w, window, cx)) };
        let list_w = self.list_width(window);
        let fields_w = self.fields_width(window);
        // said in full: the bar above has little room beside the buttons of the window
        let problem = (r.status == Status::Reading && !r.reading.problem.is_empty())
            .then(|| div().flex_shrink_0().px(px(EDGE)).py(px(8.)).bg(t.warn_soft).border_b_1().border_color(t.line).child(r.reading.problem.clone()));
        let foot = self.fields_foot(&r, cx);
        let fields = div()
            .flex()
            .flex_col()
            .h_full()
            .min_w_0()
            .bg(t.surface)
            .child(self.fields_bar(&r, cx))
            .children(problem)
            .child(div().id(SharedString::from(format!("fields-{}", r.id))).flex_1().min_h_0().overflow_y_scroll()
                .when(room != Room::Three && !r.files.is_empty(), |d| d.child(div().h(px((f32::from(window.viewport_size().height) * 0.4).max(180.))).flex().flex_col().border_b_1().border_color(t.line).child(self.picture_bar(false, cx)).child(div().flex_1().min_h_0().child(self.viewer.clone()))))
                .child(self.render_fields(&r, window, cx)))
            .children(foot);
        match room {
            Room::One => d.child(fields.flex_1()),
            Room::Two => d.child(div().w(px(list_w)).h_full().flex_shrink_0().child(self.render_list(list_w, window, cx))).child(self.divider(Edge::List, cx)).child(fields.flex_1()),
            Room::Three => d
                .child(div().w(px(list_w)).h_full().flex_shrink_0().child(self.render_list(list_w, window, cx)))
                .child(self.divider(Edge::List, cx))
                .child(div().flex().flex_col().flex_1().min_w_0().h_full().child(self.picture_bar(true, cx)).child(div().flex_1().min_h_0().child(self.viewer.clone())))
                .child(self.divider(Edge::Fields, cx))
                .child(fields.w(px(fields_w)).flex_shrink_0()),
        }
    }

    fn render_toast(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let toast = self.toast.as_ref()?;
        let t = cx.look().clone();
        let (bg, fg) = if t.dark { (t.line_strong, t.ink) } else { (t.ink, t.surface) };
        Some(deferred(
            div().absolute().bottom(px(BAR + 16.)).left(px(self.side_w)).right_0().flex().justify_center().child(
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
                    .when(toast.undo.is_some(), |d| d.child(div().id("undo").strong().cursor_pointer().text_color(if t.dark { t.accent } else { gpui_kit::rgb(0xa9d3c3).into() }).hover(|s| s.underline()).child("Rückgängig").on_click(cx.listener(|this, _, w, cx| this.take_back(w, cx))))),
            ),
        ).with_priority(5))
    }
}

/// Where the window is taken hold of to move it. Nothing that can be clicked may lie in it, or it has to `occlude`.
pub trait Drag: Sized {
    fn drag(self) -> Self;

    /// Only the bars at the upper edge move the window, not the ones further down.
    fn drag_if(self, top: bool) -> Self {
        if top { self.drag() } else { self }
    }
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
        self.cap = if side > 0. { CAPTION } else { 0. };
        self.side_w = side;
        div()
            .key_context("Desk")
            .track_focus(&self.focus)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(t.surface)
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
                // into the fields
                if let Some(i) = this.open_receipt().and(this.form.inputs.get(&groschen_model::Field::Gross)).cloned() {
                    i.update(cx, |i, cx| i.focus(w, cx));
                } else {
                    this.step(0, false, w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextPage, _, cx| this.viewer.update(cx, |v, cx| v.go(v.at + 1, cx))))
            .on_action(cx.listener(|this, _: &PreviousPage, _, cx| this.viewer.update(cx, |v, cx| v.go(v.at.saturating_sub(1), cx))))
            .when(self.resizing.is_some(), |d| {
                d.cursor_col_resize()
                    .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, w, cx| {
                        if e.pressed_button != Some(MouseButton::Left) {
                            this.resizing = None;
                            this.prefs.save();
                        }
                        let (x, all) = (f32::from(e.position.x) - this.side(w), this.width(w));
                        match this.resizing {
                            Some(Edge::List) => this.prefs.list_width = x.clamp(300., (all * 0.45).max(300.)),
                            Some(Edge::Fields) => this.prefs.fields_width = (all - x).clamp(340., 560.).min((all - 640.).max(340.)),
                            None => {}
                        }
                        cx.notify();
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.resizing = None;
                        this.prefs.save();
                        cx.notify();
                    }))
            })
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<ExternalPaths>, w, cx| this.hover_files(Some(e.event.position.x.into()), w, cx)))
            .on_drop(cx.listener(|this, p: &ExternalPaths, w, cx| {
                let files = p.paths().iter().cloned().map(groschen_intake::Incoming::Path).collect();
                this.drop_files(w.mouse_position().x.into(), files, w, cx);
            }))
            .when(side == 0., |d| d.child(self.title_bar(window, cx)))
            .child({
                let named = side > 0. && matches!(self.page, Page::Lists | Page::Settings);
                let page = match self.page {
                    _ if !ready => self.render_connect(window, cx),
                    Page::Receipts => self.panes(window, cx),
                    Page::Trips => self.render_trips(window, cx),
                    Page::People => self.render_people(window, cx),
                    Page::Lists => self.render_lists(window, cx),
                    Page::Settings => self.render_settings(cx),
                };
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .when(side > 0., |d| d.child(self.sidebar(window, cx)))
                    .child(div().flex().flex_col().flex_1().min_w_0().h_full().when(named, |d| d.child(self.page_bar(cx))).child(page))
            })
            // Windows' own buttons lie on the bar of whatever pane is on the right
            .when(self.cap > 0., |d| d.child(div().absolute().top_0().right_0().h(px(BAR)).child(caption(window.is_maximized(), cx))))
            .children(self.render_compose(window, cx))
            .children(self.render_export(window, cx))
            .children(self.render_dialog(window, cx))
            .children(self.render_hover(window, cx))
            .children(self.render_popup(window, cx))
            .children(self.render_toast(cx))
    }
}
