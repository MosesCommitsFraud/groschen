//! New receipts: from files chosen, dragged or pasted, and by hand. Nothing is asked: every file is a receipt of its
//! own, unless it is dropped onto an open one.

use crate::desk::{Desk, Room};
use crate::popup::Choice;
use crate::theme::{BAR, EDGE, Look as _, TITLE_BAR, Type as _, alpha};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::NewFile;
use groschen_intake::{Incoming, prepare};
use groschen_model::{Action, Change, Field};

/// Files are held over the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Hover {
    /// They would be added to this receipt instead of becoming new ones.
    pub receipt: Option<String>,
}

impl Desk {
    pub fn open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let c = vec![Choice::new("files", "Datei wählen").icon("file-plus"), Choice::new("hand", "Ohne Beleg").icon("pencil-simple")];
        self.choose(
            "add",
            c,
            "",
            false,
            |this, v, w, cx| match v {
                "files" => this.choose_files(w, cx),
                _ => this.add_by_hand(w, cx),
            },
            window,
            cx,
        );
    }

    fn add_by_hand(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.client.add(vec![], "", vec![Change::Date(Some(self.today()))]) {
            Ok(id) => {
                self.show_new(id, window, cx);
                let i = self.form.inputs[&groschen_model::Field::Gross].clone();
                i.update(cx, |i, cx| i.focus(window, cx));
            }
            Err(e) => self.say(e.to_string(), cx),
        }
    }

    pub fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_files_for(None, window, cx);
    }

    /// `receipt`: adds them to this one.
    pub fn choose_files_for(&mut self, receipt: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Hinzufügen".into()) });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = asked.await {
                this.update_in(cx, |this, w, cx| this.take_in(paths.into_iter().map(Incoming::Path).collect(), receipt, w, cx)).ok();
            }
        })
        .detach();
    }

    /// Every file becomes a receipt, or all of them go to `receipt`.
    pub fn take_in(&mut self, files: Vec<Incoming>, receipt: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if files.is_empty() {
            return;
        }
        self.preparing += files.len();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let (mut wrong, mut new, mut more) = (vec![], Vec::<String>::new(), vec![]);
            for f in files {
                // one after the other: recognising text needs all there is anyway
                let ready = cx.background_spawn(async move { prepare(f) }).await;
                let gone = this.update_in(cx, |this, w, cx| {
                    this.preparing -= 1;
                    match ready {
                        Ok(f) if receipt.is_some() => more.push(f),
                        Ok(f) => match this.client.add(vec![f], "", vec![]) {
                            Ok(id) => new.push(id),
                            Err(e) => wrong.push(e.to_string()),
                        },
                        Err(e) => wrong.push(e),
                    }
                    this.refresh(w, cx);
                });
                if gone.is_err() {
                    return;
                }
            }
            this.update_in(cx, |this, w, cx| {
                if let Some(receipt) = receipt.filter(|_| !more.is_empty())
                    && let Err(e) = this.add_to(receipt, more, w, cx)
                {
                    wrong.push(e);
                }
                // what nobody else reads is filled in one after the other
                let to_fill = new.iter().find(|id| this.state.receipt(id).is_some_and(|r| r.is_to_fill())).cloned();
                let fills = to_fill.is_some();
                if let Some(id) = to_fill.or(new.pop()) {
                    this.show_new(id, w, cx);
                }
                if fills {
                    this.start_filling(w, cx);
                }
                match &wrong[..] {
                    [] => {}
                    [one] => this.say(one.clone(), cx),
                    [first, rest @ ..] => this.say(format!("{first} Und {} weitere.", rest.len()), cx),
                }
            })
            .ok();
        })
        .detach();
    }

    fn add_to(&mut self, receipt: String, files: Vec<NewFile>, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let files = self.client.take_files(files).map_err(|e| e.to_string())?;
        let before = self.viewer.read(cx).pages.len();
        self.client.act(Action::AddFiles { receipt, files }).map_err(|e| e.to_string())?;
        self.refresh(window, cx);
        // where the new ones begin
        self.viewer.update(cx, |v, cx| v.go(before, cx));
        Ok(())
    }

    /// Opens a receipt that has just been made, even if it does not match the filter.
    pub fn show_new(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh(window, cx);
        if self.page != crate::desk::Page::Receipts {
            self.go(crate::desk::Page::Receipts, window, cx);
        }
        if !self.listed().contains(&id) {
            self.clear_search(window, cx);
            self.clear_filter(cx);
        }
        self.open(Some(id.clone()), window, cx);
        self.reveal(&id);
    }

    /// The amount first: it is what one looks for on the picture beside it.
    pub fn start_filling(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form.inputs[&Field::Gross].clone().update(cx, |i, cx| i.focus(window, cx));
    }

    /// The next receipt that somebody has to fill in, in the order of the list.
    pub fn next_to_fill(&self) -> Option<String> {
        let (all, open) = (self.listed(), self.open.clone());
        let at = all.iter().position(|id| Some(id) == open.as_ref()).map_or(0, |n| n + 1);
        all[at..].iter().chain(&all[..at]).find(|id| Some(*id) != open.as_ref() && self.state.receipt(id).is_some_and(|r| r.is_to_fill() && self.may_edit(r))).cloned()
    }

    /// Files or a picture from the clipboard. False when there is only text.
    pub fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        #[cfg(windows)]
        if let Some(found) = groschen_intake::drop::pasted() {
            match found {
                Ok(files) => self.take_in(files, None, window, cx),
                Err(e) => self.say(e, cx),
            }
            return true;
        }
        let Some(item) = cx.read_from_clipboard() else { return false };
        let mut files = vec![];
        for e in item.entries() {
            match e {
                ClipboardEntry::ExternalPaths(p) => files.extend(p.paths().iter().cloned().map(Incoming::Path)),
                ClipboardEntry::Image(i) => files.push(Incoming::Data { name: "Bild".into(), data: i.bytes.clone() }),
                ClipboardEntry::String(_) => {}
            }
        }
        let any = !files.is_empty();
        self.take_in(files, None, window, cx);
        any
    }

    // ---- dragging

    /// Where files would go when they are let go of at `x`.
    fn place_at(&self, x: f32, window: &Window) -> Hover {
        let receipt = self.open_receipt().filter(|r| self.may_edit(r)).filter(|_| self.room(window) == Room::One || x - self.side(window) > self.list_width(window));
        Hover { receipt: receipt.map(|r| r.id.clone()) }
    }

    pub fn hover_files(&mut self, x: Option<f32>, window: &Window, cx: &mut Context<Self>) {
        let now = x.map(|x| self.place_at(x, window));
        if self.hover != now {
            self.hover = now;
            cx.notify();
        }
    }

    pub fn drop_files(&mut self, x: f32, files: Vec<Incoming>, window: &mut Window, cx: &mut Context<Self>) {
        let to = self.place_at(x, window).receipt;
        self.hover = None;
        self.take_in(files, to, window, cx);
    }

    /// Takes over from the kit, which knows only files that exist already, and not those inside a mail.
    #[cfg(windows)]
    pub fn listen_to_drops(window: &mut Window, cx: &mut Context<Self>) {
        use futures::StreamExt as _;
        use groschen_intake::drop::{Event, take_over};
        use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
        let Ok(RawWindowHandle::Win32(h)) = window.window_handle().map(|h| h.as_raw()) else { return };
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        if let Err(e) = take_over(h.hwnd.get(), move |e| drop(tx.unbounded_send(e))) {
            return eprintln!("drag and drop: {e}");
        }
        cx.spawn_in(window, async move |this, cx| {
            while let Some(e) = rx.next().await {
                let done = this.update_in(cx, |this, w, cx| {
                    let scale = w.scale_factor();
                    match e {
                        Event::Over { x, .. } => this.hover_files(Some(x as f32 / scale), w, cx),
                        Event::Left => this.hover_files(None, w, cx),
                        Event::Dropped { x, files: Ok(files), .. } => this.drop_files(x as f32 / scale, files, w, cx),
                        Event::Dropped { files: Err(e), .. } => {
                            this.hover = None;
                            this.say(e, cx);
                        }
                    }
                });
                if done.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    pub fn render_hover(&self, window: &Window, cx: &App) -> Option<impl IntoElement + use<>> {
        let h = self.hover.as_ref()?;
        // elsewhere the kit says when it is over only by no longer having it
        if !cfg!(windows) && !self.posed && !cx.has_active_drag() {
            return None;
        }
        let t = cx.look().clone();
        let (one, side) = (self.room(window) == Room::One, self.side(window));
        let (left, text) = if h.receipt.is_some() { (if one { 0. } else { self.list_width(window) }, "Zu diesem Beleg hinzufügen") } else { (0., if self.list.rows.is_empty() { "Beleg hinzufügen" } else { "Neuer Beleg" }) };
        let width = (h.receipt.is_none() && self.open.is_some() && !one).then(|| self.list_width(window));
        Some(
            deferred(
                div().absolute().top(px(if side > 0. { 0. } else { TITLE_BAR })).bottom_0().left(px(side + left)).map(|d| match width {
                    Some(w) => d.w(px(w)),
                    None => d.right_0(),
                })
                .p(px(8.))
                .child(
                    div().size_full().flex().items_end().justify_center().pb(px(BAR + EDGE)).rounded(px(8.)).border_2().border_color(t.accent).bg(alpha(t.accent, 0.12)).child(div().px(px(14.)).py(px(8.)).rounded(px(6.)).bg(t.accent).text_color(t.on_accent).strong().child(text)),
                ),
            )
            .with_priority(4),
        )
    }
}
