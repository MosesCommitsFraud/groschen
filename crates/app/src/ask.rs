//! "Fragen": talking to the company's AI about the receipts. It only reads. What it says about a receipt leads there,
//! and an amount that is in no receipt is pointed out.

use crate::desk::Desk;
use crate::markdown::{Block, Piece, blocks, plain, words};
use crate::popup::Choice;
use crate::theme::{BAR, EDGE, Look as _, PANEL, RADIUS, Type as _};
use crate::ui::*;
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::link::proto::{MAX_BEFORE, MAX_QUESTION, Told, Turn};
use groschen_client::{Chat, Said};
use groschen_model::{format, new_id};

const WIDTH: Pixels = px(720.);

pub struct Ask {
    pub open: Option<String>,
    pub text: Entity<TextareaState>,
    /// The chat that waits for an answer. Dropping the task gives up on it.
    waits: Option<(String, Task<()>)>,
    scroll: ScrollHandle,
    _sub: Subscription,
}

impl Ask {
    pub fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 8).submit_on_enter(true).placeholder("Frage zu deinen Belegen"));
        let sub = cx.subscribe_in(&text, window, |this, _, e: &InputEvent, w, cx| match e {
            InputEvent::PressEnter { shift: false, .. } => this.send_question(w, cx),
            _ => cx.notify(),
        });
        Self { open: None, text, waits: None, scroll: ScrollHandle::new(), _sub: sub }
    }

    #[cfg(test)]
    pub fn is_waiting(&self) -> bool {
        self.waits.is_some()
    }
}

/// What a chat is called: its first question.
fn title(c: &Chat) -> String {
    c.turns.first().map(|t| t.question.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

impl Desk {
    /// Without those about the receipts of everybody while these are not shown.
    pub fn chats(&self) -> Vec<Chat> {
        self.client.chats().into_iter().filter(|c| !c.all || self.state.all).collect()
    }

    fn open_chat(&self) -> Option<Chat> {
        let id = self.ask.open.as_ref()?;
        self.chats().into_iter().find(|c| c.id == *id)
    }

    pub fn show_chat(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.ask.open = id;
        self.ask.scroll.scroll_to_bottom();
        self.ask.text.update(cx, |t, cx| t.focus(window, cx));
        cx.notify();
    }

    pub fn send_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.ask.text.read(cx).value().trim().to_string();
        if q.is_empty() || self.ask.waits.is_some() {
            return;
        }
        if q.len() > MAX_QUESTION {
            return self.say("Die Frage ist zu lang.", cx);
        }
        self.ask.text.update(cx, |t, cx| t.set_value("", window, cx));
        self.ask_this(q, window, cx);
    }

    fn ask_this(&mut self, question: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.ask.waits.is_some() {
            return;
        }
        // an older chat about one's own receipts stays about these
        let mut chat = self.open_chat().unwrap_or_else(|| Chat { id: new_id(), all: self.state.all, ..Default::default() });
        let mut before: Vec<Turn> = chat.turns.iter().rev().filter_map(|t| t.told.as_ref().map(|a| Turn { question: t.question.clone(), answer: a.text.clone() })).take(MAX_BEFORE).collect();
        before.reverse();
        chat.at = self.now();
        chat.turns.push(Said { question: question.clone(), ..Default::default() });
        let (client, id, all) = (self.client.clone(), chat.id.clone(), chat.all);
        self.client.keep_chat(chat);
        self.show_chat(Some(id.clone()), window, cx);
        let of = id.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let told = client.ask_ai(question, before, all).await;
            this.update(cx, |this, cx| {
                this.ask.waits = None;
                // thrown away in the meantime
                if let Some(mut c) = this.client.chats().into_iter().find(|c| c.id == of) {
                    if let Some(last) = c.turns.last_mut() {
                        match told {
                            Ok(t) => last.told = Some(t),
                            Err(e) => last.problem = e.to_string(),
                        }
                    }
                    this.client.keep_chat(c);
                }
                this.ask.scroll.scroll_to_bottom();
                cx.notify();
            })
            .ok();
        });
        self.ask.waits = Some((id, task));
    }

    fn give_up_asking(&mut self, cx: &mut Context<Self>) {
        self.ask.waits = None;
        cx.notify();
    }

    /// The last question once more, in place of the one that failed.
    fn ask_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut c) = self.open_chat().filter(|_| self.ask.waits.is_none()) else { return };
        let Some(last) = c.turns.pop() else { return };
        self.client.keep_chat(c);
        self.ask_this(last.question, window, cx);
    }

    fn remove_chat(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm("Gespräch löschen?", "Es ist nur auf diesem Computer gespeichert.", "Löschen", move |this, w, cx| {
            this.client.forget_chat(&id);
            if this.ask.waits.as_ref().is_some_and(|(c, _)| *c == id) {
                this.ask.waits = None;
            }
            this.show_chat(None, w, cx);
        }, window, cx);
    }

    // ---- drawing

    pub fn render_ask(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let one = self.is_narrow(window);
        let (chats, open) = (self.chats(), self.open_chat());
        let d = div().flex().flex_1().min_h_0().w_full().bg(t.surface);
        let d = if one { d } else { d.child(self.chat_list(&chats, cx).w(px(self.list_width(window).min(320.))).flex_shrink_0().border_r_1().border_color(t.line)) };
        let bar = (one || open.is_some()).then(|| {
            let name = open.as_ref().map(title).unwrap_or_default();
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
                .child(div().flex_1().min_w_0().truncate().title().child(name))
                .when(one && !chats.is_empty(), |d| {
                    d.child(icon_button("chats", "list", "Gespräche", cx).relative().child(self.anchor("chats")).on_click(cx.listener(|this, _, w, cx| {
                        let all = this.chats().iter().map(|c| Choice::new(&c.id, title(c))).collect();
                        let now = this.ask.open.clone().unwrap_or_default();
                        this.choose("chats", all, &now, false, |this, v, w, cx| this.show_chat(Some(v.into()), w, cx), w, cx);
                    })))
                    .child(icon_button("chat-new", "plus", "Neues Gespräch", cx).on_click(cx.listener(|this, _, w, cx| this.show_chat(None, w, cx))))
                })
                .children(open.as_ref().map(|c| {
                    let id = c.id.clone();
                    icon_button("chat-remove", "trash", "Gespräch löschen", cx).on_click(cx.listener(move |this, _, w, cx| this.remove_chat(id.clone(), w, cx)))
                }))
        });
        let body = match &open {
            None => self.first_questions(cx),
            Some(c) => {
                let waits = self.ask.waits.as_ref().is_some_and(|(id, _)| *id == c.id);
                let last = c.turns.len().saturating_sub(1);
                let turns: Vec<_> = c.turns.iter().enumerate().map(|(i, s)| self.turn(i, s, i == last, waits && i == last, cx)).collect();
                div().w_full().max_w(WIDTH).mx_auto().flex().flex_col().gap(px(28.)).px(px(EDGE)).py(px(24.)).children(turns)
            }
        };
        d.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h_full()
                .children(bar)
                .child(div().id("chat").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.ask.scroll).child(body))
                .child(div().flex_shrink_0().w_full().max_w(WIDTH).mx_auto().px(px(EDGE)).pb(px(20.)).child(self.question_box(window, cx))),
        )
    }

    fn chat_list(&self, chats: &[Chat], cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let rows: Vec<_> = chats.iter().enumerate().map(|(i, c)| {
            let (id, on) = (c.id.clone(), self.ask.open.as_ref() == Some(&c.id));
            div()
                .id(("chat", i))
                .flex()
                .items_center()
                .gap(px(10.))
                .h(px(40.))
                .mx(px(16.))
                .px(px(EDGE - 16.))
                .rounded(px(8.))
                .cursor_pointer()
                .tab_index(0)
                .focus_visible(|s| s.bg(t.hover))
                .map(|d| if on { d.bg(t.selected) } else { d.hover(|s| s.bg(t.hover)) })
                .child(div().flex_1().min_w_0().truncate().child(title(c)))
                .child(div().small().digits().flex_shrink_0().text_color(t.muted).child(format::day(crate::payouts::day_of(c.at), self.today())))
                .on_click(cx.listener(move |this, _, w, cx| this.show_chat(Some(id.clone()), w, cx)))
        }).collect();
        let new = button("chat-new", Kind::Plain, cx).child(icon("plus").size(px(14.))).child("Neu").on_click(cx.listener(|this, _, w, cx| this.show_chat(None, w, cx)));
        div().flex().flex_col().h_full().min_w_0().child(self.page_head("Fragen", "", cx).child(new)).child(div().id("chats").flex_1().min_h_0().overflow_y_scroll().pb(px(12.)).children(rows))
    }

    fn first_questions(&self, cx: &mut Context<Self>) -> Div {
        let some: [&'static str; 4] = if self.state.all {
            ["Wer bekommt noch Geld zurück?", "Was muss noch geprüft werden?", "Wofür wurde diesen Monat am meisten ausgegeben?", "Welche Belege sind auffällig?"]
        } else {
            ["Was ist noch offen?", "Wofür habe ich diesen Monat am meisten ausgegeben?", "Zu welchen Belegen gibt es Rückfragen?", "Was hat die letzte Reise gekostet?"]
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .max_w(WIDTH)
            .mx_auto()
            .justify_end()
            .px(px(EDGE))
            .pb(px(20.))
            .gap(px(14.))
            .child(div().headline().child("Was möchtest du wissen?"))
            .child(div().flex().flex_wrap().gap(px(8.)).children(some.into_iter().enumerate().map(|(i, q)| button(("first", i), Kind::Plain, cx).child(q).on_click(cx.listener(move |this, _, w, cx| this.ask_this(q.into(), w, cx))))))
    }

    fn turn(&self, i: usize, s: &Said, last: bool, waits: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let d = div().flex().flex_col().gap(px(14.)).child(div().flex().justify_end().child(div().max_w(relative(0.85)).min_w_0().px(px(14.)).py(px(9.)).rounded(px(PANEL)).bg(t.selected).body().child(s.question.clone())));
        match &s.told {
            Some(a) => d.child(self.told(i, a, cx)),
            None if waits => d.child(
                div().flex().items_center().gap(px(10.)).text_color(t.muted).child(spinner(16., t.muted)).child(div().flex_1().child("Sieht in den Belegen nach")).child(button("give-up", Kind::Quiet, cx).child("Abbrechen").on_click(cx.listener(|this, _, _, cx| this.give_up_asking(cx)))),
            ),
            None => {
                let why = if s.problem.is_empty() { "Keine Antwort erhalten.".to_string() } else { s.problem.clone() };
                d.child(div().flex().items_center().gap(px(10.)).child(icon("warning-circle").text_color(t.danger)).child(div().flex_1().min_w_0().child(why)).when(last, |d| d.child(button("ask-again", Kind::Plain, cx).child("Erneut fragen").on_click(cx.listener(|this, _, w, cx| this.ask_again(w, cx))))))
            }
        }
    }

    fn told(&self, i: usize, a: &Told, cx: &mut Context<Self>) -> Div {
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
        div().flex().flex_col().gap(px(8.)).children(all).children(more).children(doubt).children(left_out).child(div().flex().ml(px(-6.)).child(copy))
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
                .h(px(22.))
                .max_w(px(220.))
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

    fn question_box(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.ask.text.read(cx);
        let on = text.focus_handle(cx).is_focused(window);
        let off = text.value().trim().is_empty() || self.ask.waits.is_some();
        box_shell("question", on, cx)
            .h_auto()
            .items_end()
            .rounded(px(PANEL))
            .pl(px(2.))
            .pr(px(6.))
            .py(px(2.))
            .child(div().flex_1().min_w_0().child(textarea(&self.ask.text).appearance(false).p_0().body()))
            .child(disabled(button("send", Kind::Primary, cx), off).w(px(28.)).px_0().mb(px(4.)).child(icon("arrow-up")).aria_label("Fragen").tip("Fragen (Enter)").on_click(cx.listener(|this, _, w, cx| this.send_question(w, cx))))
    }
}
