//! "Fragen": talking to the company's AI about the receipts. It only reads. What it says about a receipt leads there,
//! and an amount that is in no receipt is pointed out.

use crate::compose::Purpose;
use crate::desk::{Desk, Page};
use crate::markdown::{Block, Piece, blocks, plain, words};
use crate::popup::Choice;
use crate::theme::{BAR, CONTROL, EDGE, Look as _, PANEL, RADIUS, Type as _, alpha};
use crate::ui::*;
use chrono::NaiveDate;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::link::proto::{MAX_BEFORE, MAX_QUESTION, Told, Turn};
use groschen_client::{Chat, Said};
use groschen_model::{Receipt, format, new_id, overview};
use std::time::Instant;

const WIDTH: Pixels = px(800.);
/// The chats beside the open one.
const LIST: f32 = 300.;
/// More receipts than these do not go with one question.
const MAX_ABOUT: usize = 12;

pub struct Ask {
    pub open: Option<String>,
    pub text: Entity<TextareaState>,
    /// Receipts that go with the next question.
    pub about: Vec<String>,
    find: Entity<InputState>,
    /// The chat whose name is being typed.
    naming: Option<(String, Entity<InputState>, Subscription)>,
    /// The chat that waits for an answer, and since when. Dropping the task gives up on it.
    waits: Option<(String, Instant, Task<()>)>,
    scroll: ScrollHandle,
    _subs: [Subscription; 2],
}

impl Ask {
    pub fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 10).submit_on_enter(true).placeholder("Frage zu deinen Belegen"));
        let sub = cx.subscribe_in(&text, window, |this, _, e: &InputEvent, w, cx| match e {
            InputEvent::PressEnter { shift: false, .. } => this.send_question(w, cx),
            _ => cx.notify(),
        });
        let find = cx.new(|cx| InputState::new(window, cx).placeholder("Gespräche suchen"));
        let found = cx.subscribe(&find, |_, _, _: &InputEvent, cx| cx.notify());
        Self { open: None, text, about: vec![], find, naming: None, waits: None, scroll: ScrollHandle::new(), _subs: [sub, found] }
    }

    /// Whether one of its fields is being typed in.
    pub fn has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.text.read(cx).focus_handle(cx).is_focused(window) || self.find.read(cx).focus_handle(cx).is_focused(window)
    }

    #[cfg(test)]
    pub fn is_waiting(&self) -> bool {
        self.waits.is_some()
    }
}

/// What a chat is called: the name it was given, or its first question.
pub fn title(c: &Chat) -> String {
    if !c.title.is_empty() {
        return c.title.clone();
    }
    c.turns.first().map(|t| t.question.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

/// When it was asked last, as the heading above it in the list.
fn age(day: NaiveDate, today: NaiveDate) -> &'static str {
    match (today - day).num_days() {
        ..=0 => "Heute",
        1 => "Gestern",
        2..=7 => "Letzte 7 Tage",
        8..=30 => "Letzte 30 Tage",
        _ => "Älter",
    }
}

fn time(at: i64) -> String {
    chrono::DateTime::from_timestamp(at, 0).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
}

impl Desk {
    /// The latest first, without those about the receipts of everybody while these are not shown.
    pub fn chats(&self) -> Vec<Chat> {
        let mut l: Vec<Chat> = self.client.chats().into_iter().filter(|c| !c.all || self.state.all).collect();
        l.sort_by_key(|c| std::cmp::Reverse(c.at));
        l
    }

    fn open_chat(&self) -> Option<Chat> {
        let id = self.ask.open.as_ref()?;
        self.chats().into_iter().find(|c| c.id == *id)
    }

    /// Only shows it: the keyboard goes to the question when somebody wants to ask one.
    pub fn show_chat(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.ask.open = id;
        self.ask.naming = None;
        self.ask.scroll.scroll_to_bottom();
        cx.notify();
    }

    pub fn new_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_chat(None, cx);
        self.ask.about.clear();
        self.ask.text.update(cx, |t, cx| t.focus(window, cx));
    }

    /// A new chat about a receipt.
    pub fn ask_about(&mut self, receipt: String, window: &mut Window, cx: &mut Context<Self>) {
        self.go(Page::Ask, window, cx);
        self.new_chat(window, cx);
        self.ask.about = vec![receipt];
    }

    pub fn send_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.ask.text.read(cx).value().trim().to_string();
        if q.is_empty() || self.ask.waits.is_some() {
            return;
        }
        let about = self.ask.about.clone();
        if self.in_full(&q, &about).len() > MAX_QUESTION {
            return self.say("Die Frage ist zu lang.", cx);
        }
        self.ask.text.update(cx, |t, cx| t.set_value("", window, cx));
        self.ask.about.clear();
        self.ask_this(q, about, window, cx);
    }

    /// A question that was dictated. It is not lost when another one is still on its way.
    pub fn ask_spoken(&mut self, question: String, window: &mut Window, cx: &mut Context<Self>) {
        self.ask.text.update(cx, |t, cx| {
            t.set_value(question, window, cx);
            t.focus(window, cx);
        });
        self.send_question(window, cx);
    }

    /// The question with the receipts that go with it, in the words the AI knows them by.
    fn in_full(&self, question: &str, about: &[String]) -> String {
        let lines: Vec<String> = about.iter().filter_map(|id| self.state.receipt(id)).map(|r| {
            let parts = [r.title().to_string(), if r.fields.merchant == r.title() { String::new() } else { r.fields.merchant.clone() }, format::date(overview::day_of(r)), r.euro().map(|e| format::money(e, "EUR")).unwrap_or_default()];
            format!("- {}", parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", "))
        }).collect();
        if lines.is_empty() { question.into() } else { format!("{question}\n\nEs geht um:\n{}", lines.join("\n")) }
    }

    fn ask_this(&mut self, question: String, about: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.ask.waits.is_some() {
            return;
        }
        // an older chat about one's own receipts stays about these
        let mut chat = self.open_chat().unwrap_or_else(|| Chat { id: new_id(), all: self.state.all, ..Default::default() });
        let mut before: Vec<Turn> = chat.turns.iter().rev().filter_map(|t| t.told.as_ref().map(|a| Turn { question: self.in_full(&t.question, &t.about), answer: a.text.clone() })).take(MAX_BEFORE).collect();
        before.reverse();
        let sent = self.in_full(&question, &about);
        chat.at = self.now();
        chat.turns.push(Said { question, about, at: chat.at, ..Default::default() });
        let (client, id, all) = (self.client.clone(), chat.id.clone(), chat.all);
        self.client.keep_chat(chat);
        self.show_chat(Some(id.clone()), cx);
        let (of, since) = (id.clone(), Instant::now());
        let task = cx.spawn_in(window, async move |this, cx| {
            let told = client.ask_ai(sent, before, all).await;
            this.update(cx, |this, cx| {
                this.ask.waits = None;
                // thrown away in the meantime
                if let Some(mut c) = this.client.chats().into_iter().find(|c| c.id == of) {
                    if let Some(last) = c.turns.last_mut() {
                        last.took = since.elapsed().as_secs() as u32;
                        match told {
                            Ok(t) => last.told = Some(t),
                            Err(e) => last.problem = e.to_string(),
                        }
                    }
                    this.client.keep_chat(c);
                }
                // whoever reads another one is left alone
                if this.ask.open.as_ref() == Some(&of) {
                    this.ask.scroll.scroll_to_bottom();
                }
                cx.notify();
            })
            .ok();
        });
        self.ask.waits = Some((id, since, task));
    }

    fn give_up_asking(&mut self, cx: &mut Context<Self>) {
        self.ask.waits = None;
        cx.notify();
    }

    /// The last question once more, in place of the answer it got.
    fn ask_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut c) = self.open_chat().filter(|_| self.ask.waits.is_none()) else { return };
        let Some(last) = c.turns.pop() else { return };
        self.client.keep_chat(c);
        self.ask_this(last.question, last.about, window, cx);
    }

    fn remove_chat(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm("Gespräch löschen?", "Es ist nur auf diesem Computer gespeichert.", "Löschen", move |this, _, cx| {
            this.client.forget_chat(&id);
            if this.ask.waits.as_ref().is_some_and(|(c, ..)| *c == id) {
                this.ask.waits = None;
            }
            if this.ask.open.as_ref() == Some(&id) {
                this.show_chat(None, cx);
            }
            cx.notify();
        }, window, cx);
    }

    fn name_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.open_chat() else { return };
        let name = cx.new(|cx| InputState::new(window, cx).default_value(title(&c)));
        let sub = cx.subscribe_in(&name, window, |this, _, e: &InputEvent, w, cx| match e {
            InputEvent::PressEnter { .. } => {
                this.take_chat_name(cx);
                w.focus(&this.focus, cx);
            }
            InputEvent::Blur => this.take_chat_name(cx),
            _ => cx.notify(),
        });
        name.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        self.ask.naming = Some((c.id, name, sub));
        cx.notify();
    }

    fn take_chat_name(&mut self, cx: &mut Context<Self>) {
        let Some((id, name, _)) = self.ask.naming.take() else { return };
        let name = name.read(cx).value().trim().to_string();
        if let Some(mut c) = self.client.chats().into_iter().find(|c| c.id == id).filter(|c| title(c) != name) {
            // an emptied one is called after its first question again
            c.title = name;
            self.client.keep_chat(c);
        }
        cx.notify();
    }

    /// Esc while a name is typed. False when none is.
    pub fn stop_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let was = self.ask.naming.take().is_some();
        if was {
            window.focus(&self.focus, cx);
            cx.notify();
        }
        was
    }

    /// A receipt for the next question.
    fn add_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut all: Vec<&Receipt> = self.state.receipts.iter().filter(|r| r.deleted.is_none() && !self.ask.about.contains(&r.id)).collect();
        overview::sort(&mut all);
        if all.is_empty() || self.ask.about.len() >= MAX_ABOUT {
            return self.say(if all.is_empty() { "Es gibt keine weiteren Belege." } else { "Mehr Belege passen nicht zu einer Frage." }, cx);
        }
        let choices = all.iter().map(|r| {
            let detail = [self.short_day(r), r.euro().map(|e| format::money(e, "EUR")).unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ");
            Choice::new(&r.id, r.title()).icon(category_icon(&r.fields.category)).detail(detail)
        }).collect();
        self.choose("ask-about", choices, "", false, |this, v, w, cx| {
            this.ask.about.push(v.into());
            this.ask.text.update(cx, |t, cx| t.focus(w, cx));
        }, window, cx);
    }

    // ---- drawing

    pub fn render_ask(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let one = self.is_narrow(window);
        let (chats, open) = (self.chats(), self.open_chat());
        let d = div().flex().flex_1().min_h_0().w_full().bg(t.surface);
        let d = if one { d } else { d.child(self.chat_list(&chats, window, cx).w(px(LIST)).flex_shrink_0().border_r_1().border_color(t.line)) };
        let body = match &open {
            None => self.first_questions(cx),
            Some(c) => {
                let waits = self.ask.waits.as_ref().is_some_and(|(id, ..)| *id == c.id);
                let last = c.turns.len().saturating_sub(1);
                let turns: Vec<_> = c.turns.iter().enumerate().map(|(i, s)| self.turn(i, s, i == last, waits && i == last, cx)).collect();
                div().w_full().max_w(WIDTH).mx_auto().flex().flex_col().gap(px(32.)).px(px(EDGE)).pt(px(28.)).pb(px(40.)).children(turns)
            }
        };
        // another chat comes in as a whole
        let shown = SharedString::from(format!("chat-in-{}", self.ask.open.as_deref().unwrap_or("new")));
        d.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h_full()
                .when(one || open.is_some(), |d| d.child(self.chat_bar(open.as_ref(), &chats, one, window, cx)))
                .child(enter(div().flex().flex_col().flex_1().min_h_0().child(div().id("chat").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.ask.scroll).child(body)), shown, 200, 6.))
                .child(div().flex_shrink_0().w_full().max_w(WIDTH).mx_auto().px(px(EDGE)).pb(px(20.)).child(self.question_box(open.as_ref(), window, cx))),
        )
    }

    /// What the open chat is called, and what can be done with it.
    fn chat_bar(&self, open: Option<&Chat>, chats: &[Chat], one: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let naming = self.ask.naming.as_ref().filter(|(id, ..)| open.is_some_and(|c| c.id == *id)).map(|(_, i, _)| i.clone());
        let name = match &naming {
            Some(i) => {
                let on = i.read(cx).focus_handle(cx).is_focused(window);
                div().flex().flex_1().min_w_0().ml(px(-8.)).child(field_shell("chat-name", on, false, cx).w(px(420.)).max_w_full().child(div().flex_1().min_w_0().child(input(i).appearance(false).px_0().body().aria_label("Name des Gesprächs"))))
            }
            None => div().flex().flex_1().min_w_0().items_center().gap(px(4.)).child(div().min_w_0().truncate().title().child(open.map(title).unwrap_or_default())).when(open.is_some(), |d| {
                d.child(icon_button("chat-rename", "pencil-simple", "Umbenennen", cx).on_click(cx.listener(|this, _, w, cx| this.name_chat(w, cx))))
            }),
        };
        div()
            .flex()
            .h(px(BAR))
            .flex_shrink_0()
            .items_center()
            .gap(px(4.))
            .pl(px(EDGE))
            .pr(px(14.))
            .border_b_1()
            .border_color(t.line)
            .child(name)
            .when(one && !chats.is_empty(), |d| {
                d.child(icon_button("chats", "list", "Gespräche", cx).relative().child(self.anchor("chats")).on_click(cx.listener(|this, _, w, cx| {
                    let all = this.chats().iter().map(|c| Choice::new(&c.id, title(c))).collect();
                    let now = this.ask.open.clone().unwrap_or_default();
                    this.choose("chats", all, &now, false, |this, v, _, cx| this.show_chat(Some(v.into()), cx), w, cx);
                })))
                .child(icon_button("chat-new", "plus", "Neues Gespräch", cx).on_click(cx.listener(|this, _, w, cx| this.new_chat(w, cx))))
            })
            .children(open.map(|c| {
                let id = c.id.clone();
                icon_button("chat-remove", "trash", "Gespräch löschen", cx).on_click(cx.listener(move |this, _, w, cx| this.remove_chat(id.clone(), w, cx)))
            }))
    }

    /// All chats by when they were asked last, with a search through questions and answers.
    fn chat_list(&self, chats: &[Chat], window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let q = self.ask.find.read(cx).value().trim().to_lowercase();
        let fits = |c: &Chat| q.is_empty() || title(c).to_lowercase().contains(&q) || c.turns.iter().any(|t| t.question.to_lowercase().contains(&q) || t.told.as_ref().is_some_and(|a| a.text.to_lowercase().contains(&q)));
        let mut group = "";
        let mut rows = vec![];
        for (i, c) in chats.iter().enumerate().filter(|(_, c)| fits(c)) {
            let day = crate::payouts::day_of(c.at);
            let of = age(day, self.today());
            if std::mem::replace(&mut group, of) != of {
                rows.push(div().px(px(10.)).pt(px(if rows.is_empty() { 4. } else { 18. })).pb(px(6.)).small().strong().text_color(t.muted).child(of).into_any_element());
            }
            let (id, gone, on) = (c.id.clone(), c.id.clone(), self.ask.open.as_ref() == Some(&c.id));
            let busy = self.ask.waits.as_ref().is_some_and(|(id, ..)| *id == c.id);
            let n = c.turns.len();
            let second = match (busy, c.turns.last().is_some_and(|t| t.told.is_none())) {
                (true, _) => "Antwort kommt".to_string(),
                (_, true) => "Ohne Antwort".to_string(),
                _ => format!("{n} {}{}", if n == 1 { "Frage" } else { "Fragen" }, if self.state.me.admin && !c.all { ", nur meine Belege" } else { "" }),
            };
            let when = if day == self.today() { time(c.at) } else { format!("{}. {}", chrono::Datelike::day(&day), crate::list::short_month(day)) };
            let name = SharedString::from(format!("chat-{}", c.id));
            rows.push(
                div()
                    .id(("chat", i))
                    .group(name.clone())
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap(px(1.))
                    .mb(px(2.))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(RADIUS))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .tab_index(0)
                    .focus_visible(|s| s.border_color(t.accent))
                    .map(|d| if on { d.bg(t.selected) } else { d.hover(|s| s.bg(t.hover)) })
                    .child(div().truncate().map(|d| if on { d.strong() } else { d.text_color(t.mid) }).child(title(c)))
                    .child(div().flex().items_center().gap(px(6.)).small().text_color(t.muted).when(busy, |d| d.child(spinner(12., t.coin()))).child(div().flex_1().min_w_0().truncate().child(second)).child(div().digits().flex_shrink_0().group_hover(name.clone(), |s| s.opacity(0.)).child(when)))
                    // in place of the time
                    .child(div().absolute().right(px(4.)).bottom(px(2.)).opacity(0.).group_hover(name, |s| s.opacity(1.)).child(icon_button(("chat-drop", i), "trash", "Gespräch löschen", cx).h(px(26.)).w(px(26.)).on_click(cx.listener(move |this, _, w, cx| {
                        cx.stop_propagation();
                        this.remove_chat(gone.clone(), w, cx)
                    }))))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_chat(Some(id.clone()), cx)))
                    .into_any_element(),
            );
        }
        let none = rows.is_empty().then(|| div().px(px(10.)).py(px(6.)).text_color(t.muted).child(if chats.is_empty() { "Noch keine Gespräche" } else { "Nichts gefunden" }));
        let on = self.ask.find.read(cx).focus_handle(cx).is_focused(window);
        let find = box_shell("find-chat", on, cx).h(px(CONTROL)).px(px(9.)).child(icon("magnifying-glass").size(px(14.)).text_color(t.muted)).child(div().flex_1().min_w_0().child(input(&self.ask.find).appearance(false).px_0().body().aria_label("Gespräche suchen")));
        let new = button("chat-new", Kind::Plain, cx).child(icon("plus").size(px(14.))).child("Neu").on_click(cx.listener(|this, _, w, cx| this.new_chat(w, cx)));
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_w_0()
            .child(self.page_head("Fragen", "", cx).pr(px(14.)).child(new))
            .child(div().flex_shrink_0().pl(px(14.)).pr(px(14.)).pb(px(12.)).child(find))
            .child(div().id("chats").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().px(px(14.)).pb(px(12.)).children(rows).children(none))
    }

    /// In the middle of an empty chat: what could be asked.
    fn first_questions(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let some: [(&'static str, &'static str); 4] = if self.state.all {
            [("hand-coins", "Wer bekommt noch Geld zurück?"), ("checks", "Was muss noch geprüft werden?"), ("chart-bar", "Wofür wurde diesen Monat am meisten ausgegeben?"), ("warning-circle", "Welche Belege sind auffällig?")]
        } else {
            [("hourglass-medium", "Was ist noch offen?"), ("chart-bar", "Wofür habe ich diesen Monat am meisten ausgegeben?"), ("question", "Zu welchen Belegen gibt es Rückfragen?"), ("suitcase-rolling", "Was hat die letzte Reise gekostet?")]
        };
        let card = |i: usize, sign: &'static str, q: &'static str, cx: &mut Context<Self>| {
            panel(cx)
                .id(("first", i))
                .w_auto()
                .flex_1()
                .min_w(px(260.))
                .flex_row()
                .items_center()
                .gap(px(12.))
                .px(px(14.))
                .py(px(13.))
                .cursor_pointer()
                .tab_index(0)
                .role(Role::Button)
                .focus_visible(|s| s.border_color(t.accent))
                .hover(|s| s.border_color(t.line_strong).bg(t.hover))
                .child(icon(sign).size(px(18.)).text_color(t.muted))
                .child(div().flex_1().min_w_0().child(q))
                .on_click(cx.listener(move |this, _, w, cx| {
                    let about = std::mem::take(&mut this.ask.about);
                    this.ask_this(q.into(), about, w, cx)
                }))
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .max_w(WIDTH)
            .mx_auto()
            .justify_center()
            .px(px(EDGE))
            .py(px(24.))
            .gap(px(26.))
            .child(div().text_center().text_size(px(30.)).line_height(px(38.)).strong().child("Was möchtest du wissen?"))
            .child(div().flex().flex_wrap().gap(px(10.)).children(some.into_iter().enumerate().map(|(i, (sign, q))| card(i, sign, q, cx))))
    }

    fn turn(&self, i: usize, s: &Said, last: bool, waits: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let about: Vec<_> = s.about.iter().enumerate().filter_map(|(n, id)| self.cited(i, 1000 + n, id, cx)).collect();
        let asked = div()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(6.))
            .child(div().max_w(relative(0.82)).min_w_0().px(px(15.)).py(px(10.)).rounded(px(12.)).border_1().border_color(t.line).bg(if t.dark { t.raised } else { t.paper }).text_size(px(15.)).line_height(px(23.)).child(s.question.clone()))
            .when(!about.is_empty(), |d| d.child(div().flex().flex_wrap().justify_end().gap(px(6.)).children(about)));
        let d = div().flex().flex_col().gap(px(18.)).child(asked);
        match &s.told {
            Some(a) => d.child(self.told(i, s, a, last, cx)),
            None if waits => {
                let secs = self.ask.waits.as_ref().map_or(0, |(_, since, _)| since.elapsed().as_secs());
                d.child(
                    div().flex().items_center().gap(px(10.)).text_color(t.muted).child(spinner(16., t.coin())).child(div().child("Sieht in den Belegen nach")).when(secs > 2, |d| d.child(div().digits().small().text_color(t.faint).child(format!("{secs} s")))).child(div().flex_1()).child(button("give-up", Kind::Quiet, cx).child("Abbrechen").on_click(cx.listener(|this, _, _, cx| this.give_up_asking(cx)))),
                )
            }
            None => {
                let why = if s.problem.is_empty() { "Keine Antwort erhalten.".to_string() } else { s.problem.clone() };
                d.child(div().flex().items_center().gap(px(10.)).px(px(14.)).py(px(10.)).rounded(px(PANEL)).border_1().border_color(alpha(t.danger, 0.3)).bg(alpha(t.danger, 0.06)).child(icon("warning-circle").text_color(t.danger)).child(div().flex_1().min_w_0().child(why)).when(last, |d| d.child(button("ask-again", Kind::Plain, cx).child("Erneut fragen").on_click(cx.listener(|this, _, w, cx| this.ask_again(w, cx))))))
            }
        }
    }

    fn told(&self, i: usize, s: &Said, a: &Told, last: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let mut n = 0;
        let mut all = vec![];
        for b in blocks(&a.text) {
            all.push(match b {
                Block::Heading(h) => self.flow(i, &mut n, &h, cx).strong().pt(px(4.)),
                Block::Text(x) => self.flow(i, &mut n, &x, cx),
                Block::Item(depth, number, x) => {
                    let sign = if number.is_empty() { "–".to_string() } else { number };
                    div().flex().pl(px(depth as f32 * 18.)).child(div().w(px(20.)).flex_shrink_0().digits().text_color(t.muted).child(sign)).child(self.flow(i, &mut n, &x, cx).flex_1())
                }
                Block::Table(rows) => {
                    let rows = rows.iter().enumerate().map(|(r, cells)| {
                        let cells: Vec<_> = cells.iter().map(|c| self.flow(i, &mut n, c, cx).flex_1()).collect();
                        div().flex().gap(px(16.)).px(px(12.)).py(px(8.)).when(r == 0, |d| d.small().text_color(t.muted)).children(cells)
                    }).collect();
                    card(rows, cx)
                }
            });
        }
        let more = (!a.cites.is_empty()).then(|| div().flex().flex_wrap().gap(px(6.)).children(a.cites.iter().take(12).filter_map(|id| { n += 1; self.cited(i, n, id, cx) }).collect::<Vec<_>>()));
        let doubt = (!a.doubtful.is_empty()).then(|| {
            let text = format!("Steht in keinem Beleg und keiner Summe: {}", a.doubtful.join(", "));
            div().flex().items_start().gap(px(8.)).px(px(12.)).py(px(8.)).rounded(px(RADIUS)).border_1().border_color(t.warn_line).bg(t.warn_soft).text_color(t.warn).child(icon("warning-circle").mt(px(2.))).child(div().flex_1().min_w_0().child(text))
        });
        let left_out = (a.left_out > 0).then(|| {
            let text = if a.left_out == 1 { "1 Beleg fehlt hier: Die Person nutzt die KI nicht.".to_string() } else { format!("{} Belege fehlen hier: Ihre Personen nutzen die KI nicht.", a.left_out) };
            div().small().text_color(t.muted).child(text)
        });
        let text = a.text.clone();
        let copy = icon_button(("copy-told", i), "copy", "Kopieren", cx).on_click(cx.listener(move |this, _, _, cx| {
            let text = plain(&text, |id| this.state.receipt(id).map(|r| r.title().to_string()));
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            this.say("Antwort kopiert", cx);
        }));
        // who answered, how long it took and when
        let facts = [a.model.clone(), if s.took > 0 { format!("{} s", s.took) } else { String::new() }, if s.at > 0 { time(s.at) } else { String::new() }].into_iter().filter(|f| !f.is_empty()).collect::<Vec<_>>().join("   ");
        let again = icon_button(("told-again", i), "arrow-clockwise", "Erneut fragen", cx).on_click(cx.listener(|this, _, w, cx| this.ask_again(w, cx)));
        div().flex().flex_col().gap(px(10.)).text_size(px(15.)).line_height(px(24.)).children(all).children(more).children(doubt).children(left_out).child(
            div().flex().items_center().ml(px(-8.)).gap(px(2.)).child(copy).when(last && self.ask.waits.is_none(), |d| d.child(again)).child(div().flex_1()).child(div().min_w_0().truncate().meta().font_weight(FontWeight::NORMAL).text_color(t.faint).child(facts)),
        )
    }

    /// Text that wraps, with receipts in it that can be opened. `n` counts them.
    fn flow(&self, turn: usize, n: &mut usize, text: &str, cx: &mut Context<Self>) -> Div {
        let all: Vec<_> = words(text).into_iter().map(|w| {
            div().flex().min_w_0().items_center().children(w.into_iter().filter_map(|p| match p {
                Piece::Word(w, bold) => Some(div().min_w_0().when(bold, |d| d.font_weight(FontWeight::SEMIBOLD)).child(w).into_any_element()),
                Piece::Cite(id) => {
                    *n += 1;
                    self.cited(turn, *n, &id, cx)
                }
            }).collect::<Vec<_>>())
        }).collect();
        div().flex().flex_wrap().min_w_0().gap_x(px(3.5)).gap_y(px(2.)).items_center().digits().children(all)
    }

    /// A receipt named in an answer. None when it is not there any more.
    fn cited(&self, turn: usize, n: usize, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = cx.look().clone();
        let r = self.state.receipt(id)?;
        let go = r.id.clone();
        let tip = [r.title().to_string(), self.short_day(r), r.euro().map(|e| format::money(e, "EUR")).unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        Some(
            div()
                .id(SharedString::from(format!("cite-{turn}-{n}")))
                .flex()
                .h(px(24.))
                .max_w(px(260.))
                .items_center()
                .gap(px(5.))
                .px(px(7.))
                .rounded(px(RADIUS))
                .border_1()
                .border_color(t.line_strong)
                .bg(t.card)
                .small()
                .cursor_pointer()
                .tab_index(0)
                .role(Role::Link)
                .focus_visible(|s| s.border_color(t.accent))
                .hover(|s| s.bg(t.hover))
                .child(icon(category_icon(&r.fields.category)).size(px(12.)).text_color(t.muted))
                .child(div().min_w_0().truncate().child(r.title().to_string()))
                .tip(tip)
                .on_click(cx.listener(move |this, _, w, cx| this.go_to_receipt(go.clone(), w, cx)))
                .into_any_element(),
        )
    }

    /// The question: what it is about on top, what is typed, and below it what else belongs to it.
    fn question_box(&self, open: Option<&Chat>, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let text = self.ask.text.read(cx);
        let on = text.focus_handle(cx).is_focused(window);
        let busy = self.ask.waits.is_some();
        let off = text.value().trim().is_empty() || busy;
        let about: Vec<_> = self.ask.about.iter().enumerate().filter_map(|(i, id)| {
            let r = self.state.receipt(id)?;
            let gone = id.clone();
            Some(
                div()
                    .flex()
                    .h(px(28.))
                    .max_w(px(260.))
                    .items_center()
                    .gap(px(6.))
                    .pl(px(8.))
                    .pr(px(3.))
                    .rounded(px(RADIUS))
                    .border_1()
                    .border_color(t.line_strong)
                    .bg(t.surface)
                    .small()
                    .child(icon(category_icon(&r.fields.category)).size(px(13.)).text_color(t.muted))
                    .child(div().min_w_0().truncate().child(r.title().to_string()))
                    .child(icon_button(("about-drop", i), "x", "Entfernen", cx).size(px(22.)).child(div()).on_click(cx.listener(move |this, _, _, cx| {
                        this.ask.about.retain(|a| *a != gone);
                        cx.notify();
                    }))),
            )
        }).collect();
        let admin = self.state.me.admin;
        // an open chat stays about what it began with
        let all = open.map_or(self.state.all, |c| c.all);
        let scope = button("ask-scope", Kind::Quiet, cx).relative().px(px(8.)).font_weight(FontWeight::NORMAL).child(icon(if all { "users" } else { "user" })).child(if all { "Alle Belege" } else { "Meine Belege" });
        let scope = if open.is_none() && admin {
            scope.child(self.anchor("ask-scope")).child(icon("caret-down").size(px(11.))).on_click(cx.listener(|this, _, w, cx| {
                let c = vec![Choice::new("all", "Alle Belege").icon("users"), Choice::new("mine", "Nur meine Belege").icon("user")];
                this.choose("ask-scope", c, if this.state.all { "all" } else { "mine" }, false, |this, v, w, cx| this.switch_all(v == "all", w, cx), w, cx);
            }))
        } else {
            scope.cursor_default().when(admin, |d| d.tip("Gilt für das ganze Gespräch"))
        };
        let model = self.model().map(str::to_string).filter(|_| self.width(window) >= 640.).map(|m| div().flex().min_w_0().items_center().gap(px(6.)).px(px(8.)).text_size(px(13.5)).text_color(t.muted).child(icon("cpu")).child(div().min_w_0().truncate().child(m)));
        let send = div()
            .id("send")
            .flex()
            .size(px(34.))
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(px(PANEL))
            .border_1()
            .role(Role::Button)
            .aria_label("Fragen")
            .tab_index(0)
            .focus_visible(|s| s.border_color(t.ink))
            .tip("Fragen (Enter)")
            .map(|d| {
                if busy {
                    d.bg(t.selected).border_color(transparent_black()).child(spinner(16., t.muted))
                } else if off {
                    d.bg(t.selected).border_color(transparent_black()).text_color(t.faint).child(icon("arrow-up"))
                } else {
                    d.bg(t.primary).border_color(t.primary_line).text_color(t.on_primary).cursor_pointer().hover(|s| s.bg(t.primary_hover)).child(icon("arrow-up"))
                }
            })
            .on_click(cx.listener(|this, _, w, cx| this.send_question(w, cx)));
        let words = self.ask.text.clone();
        div()
            .id("question")
            .flex()
            .flex_col()
            .rounded(px(12.))
            .border_1()
            .border_color(if on { alpha(t.ink, 0.3) } else { t.line_strong })
            .bg(t.card)
            .shadow(vec![BoxShadow { color: alpha(t.shadow, if t.dark { 0.5 } else { 0.4 }), offset: point(px(0.), px(4.)), blur_radius: px(14.), spread_radius: px(-6.), inset: false }])
            .when(!about.is_empty(), |d| d.child(div().flex().flex_wrap().gap(px(6.)).px(px(12.)).pt(px(12.)).children(about)))
            // the whole box takes the click, not only the lines in it
            .child(div().id("question-text").px(px(6.)).pt(px(6.)).cursor_text().on_click(move |_, w, cx| words.update(cx, |x, cx| x.focus(w, cx))).child(textarea(&self.ask.text).appearance(false).p_0().text_size(px(15.)).line_height(px(23.))))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .px(px(8.))
                    .pb(px(8.))
                    .child(button("ask-about", Kind::Quiet, cx).relative().px(px(8.)).font_weight(FontWeight::NORMAL).child(self.anchor("ask-about")).child(icon("receipt")).child("Beleg").tip("Einen Beleg zur Frage nehmen").on_click(cx.listener(|this, _, w, cx| this.add_about(w, cx))))
                    .child(scope)
                    .children(model)
                    .child(div().flex_1())
                    .when(self.state.dictation, |d| d.child(icon_button("ask-dictate", "microphone", "Frage diktieren", cx).on_click(cx.listener(|this, _, w, cx| this.compose(Purpose::Ask, true, w, cx)))))
                    .child(div().pl(px(4.)).child(send)),
            )
            .map(|d| div().w_full().child(d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn chats_are_grouped_by_their_age() {
        let d = |m, d| NaiveDate::from_ymd_opt(2027, m, d).unwrap();
        let today = d(3, 2);
        // a clock that was wrong for a while does not make a group of its own
        assert_eq!([d(3, 3), d(3, 2), d(3, 1), d(2, 23), d(2, 22), d(1, 31), d(1, 30)].map(|x| age(x, today)), ["Heute", "Heute", "Gestern", "Letzte 7 Tage", "Letzte 30 Tage", "Letzte 30 Tage", "Älter"]);
    }

    #[::core::prelude::v1::test]
    fn a_chat_is_called_by_its_name_or_its_first_question() {
        let mut c = Chat { turns: vec![Said { question: "Was ist\n offen?".into(), ..Default::default() }], ..Default::default() };
        assert_eq!(title(&c), "Was ist offen?");
        c.title = "Januar".into();
        assert_eq!(title(&c), "Januar");
    }
}
