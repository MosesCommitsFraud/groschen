//! A few sentences, typed or dictated: a new receipt, something to add to one, or a question to its owner.

use crate::desk::Desk;
use crate::record::{LONGEST, Recorder};
use crate::theme::{EDGE, Look as _, TITLE_BAR, Type as _};
use crate::ui::*;
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_model::{Action, Status};
use std::time::Duration;

actions!(compose, [Send, Leave]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new(crate::desk::main_key!("enter"), Send, Some("Compose")), KeyBinding::new("escape", Leave, Some("Compose")), KeyBinding::new("escape", Leave, Some("Dialog"))]);
}

#[derive(Clone, PartialEq)]
pub enum Purpose {
    New,
    /// To this receipt.
    Add(String),
    Question(Vec<String>),
    TripQuestion(String),
    /// Why these receipts are not refunded.
    Reject(Vec<String>),
    RejectTrip(String),
    /// To the AI.
    Ask,
}

pub struct Compose {
    purpose: Purpose,
    pub text: Entity<TextareaState>,
    /// What was there before the recording; the recording goes after it.
    before: String,
    opening: bool,
    recorder: Option<Recorder>,
    /// Said, but not yet text: kept until it is, because nobody likes to say things twice.
    said: Option<Vec<u8>>,
    busy: bool,
    problem: Option<String>,
    /// Answers for older recordings come too late.
    run: u64,
    back: Option<FocusHandle>,
    _sub: Subscription,
}

fn join(before: &str, said: &str) -> String {
    match (before.trim_end(), said.trim()) {
        (b, "") => b.into(),
        ("", s) => s.into(),
        (b, s) => format!("{b} {s}"),
    }
}

impl Desk {
    pub fn compose(&mut self, purpose: Purpose, dictate: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.take_all(window, cx);
        let hint = match &purpose {
            Purpose::New => "Taxi vom Bahnhof zum Kunden, 23,50 bar",
            Purpose::Add(_) => "Essen mit zwei Kunden, auf Kostenstelle Vertrieb",
            Purpose::Question(_) | Purpose::TripQuestion(_) => "Was fehlt oder ist unklar?",
            Purpose::Reject(_) | Purpose::RejectTrip(_) => "Warum wird das nicht erstattet?",
            Purpose::Ask => "Was möchtest du wissen?",
        };
        let text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 12).placeholder(hint));
        let sub = cx.subscribe(&text, |_, _, e: &InputEvent, cx| {
            if let InputEvent::Change = e {
                cx.notify();
            }
        });
        let back = window.focused(cx);
        text.update(cx, |t, cx| t.focus(window, cx));
        self.compose = Some(Compose { purpose, text, before: String::new(), opening: false, recorder: None, said: None, busy: false, problem: None, run: 0, back, _sub: sub });
        if dictate {
            self.start_recording(window, cx);
        }
        cx.notify();
    }

    pub fn leave_compose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = self.compose.take() {
            self.adding_for = None;
            match c.back {
                Some(b) => window.focus(&b, cx),
                None => window.focus(&self.list_focus, cx),
            }
            cx.notify();
        }
    }

    fn start_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let demo = self.client.is_demo();
        let Some(c) = self.compose.as_mut().filter(|c| c.recorder.is_none() && !c.opening && !c.busy) else { return };
        c.before = c.text.read(cx).value().to_string();
        (c.opening, c.problem, c.said) = (true, None, None);
        c.run += 1;
        let run = c.run;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let r = if demo { Ok(Recorder::silent()) } else { cx.background_spawn(async { Recorder::start() }).await };
            let running = this.update(cx, |this, cx| {
                let Some(c) = this.compose.as_mut().filter(|c| c.run == run) else { return false };
                c.opening = false;
                match r {
                    Ok(r) => c.recorder = Some(r),
                    Err(e) => c.problem = Some(e),
                }
                cx.notify();
                c.recorder.is_some()
            });
            if !running.unwrap_or(false) {
                return;
            }
            // the level moves, and the longest time is kept
            loop {
                cx.background_executor().timer(Duration::from_millis(70)).await;
                let on = this.update_in(cx, |this, w, cx| {
                    let Some(r) = this.compose.as_ref().filter(|c| c.run == run).and_then(|c| c.recorder.as_ref()) else { return false };
                    if r.is_over() {
                        this.stop_recording(false, w, cx);
                    }
                    cx.notify();
                    true
                });
                if !on.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
        self.listen_in(run, window, cx);
    }

    /// Shows what has been understood so far. Mistakes are ignored here: the end counts.
    fn listen_in(&mut self, run: u64, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(1800)).await;
                let Ok(Some(so_far)) = this.update(cx, |this, _| {
                    let c = this.compose.as_ref().filter(|c| c.run == run && (c.recorder.is_some() || c.opening))?;
                    Some(c.recorder.as_ref().map(Recorder::so_far))
                }) else {
                    return;
                };
                let Some(r) = so_far.filter(|r| r.is_useful()) else { continue };
                let wav = cx.background_spawn(async move { r.wav() }).await;
                let Ok(said) = client.transcribe(wav).await else { continue };
                this.update_in(cx, |this, w, cx| {
                    if let Some(c) = this.compose.as_mut().filter(|c| c.run == run && c.recorder.is_some()) {
                        let all = join(&c.before, &said);
                        c.text.update(cx, |t, cx| t.set_value(all, w, cx));
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    /// `send`: as soon as the text is there.
    fn stop_recording(&mut self, send: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.compose.as_mut() else { return };
        let Some(r) = c.recorder.take() else { return };
        let so_far = r.so_far();
        drop(r);
        if !so_far.is_useful() {
            cx.notify();
            return;
        }
        c.busy = true;
        let run = c.run;
        cx.spawn_in(window, async move |this, cx| {
            let wav = cx.background_spawn(async move { so_far.wav() }).await;
            this.update_in(cx, |this, w, cx| {
                if let Some(c) = this.compose.as_mut().filter(|c| c.run == run) {
                    c.said = Some(wav);
                    this.understand(send, w, cx);
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn understand(&mut self, send: bool, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let Some(c) = self.compose.as_mut() else { return };
        let Some(wav) = c.said.clone() else { return };
        (c.busy, c.problem) = (true, None);
        let run = c.run;
        cx.spawn_in(window, async move |this, cx| {
            let said = client.transcribe(wav).await;
            this.update_in(cx, |this, w, cx| {
                let Some(c) = this.compose.as_mut().filter(|c| c.run == run) else { return };
                c.busy = false;
                match said {
                    Ok(s) => {
                        c.said = None;
                        let all = join(&c.before, &s);
                        c.text.update(cx, |t, cx| {
                            t.set_value(all, w, cx);
                            t.focus(w, cx);
                        });
                        if send {
                            this.send_compose(w, cx);
                        } else if s.trim().is_empty() {
                            c.problem = Some("Es war nichts zu verstehen.".into());
                        }
                    }
                    Err(e) => c.problem = Some(e.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn send_compose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.compose.as_ref() else { return };
        if c.recorder.is_some() {
            return self.stop_recording(true, window, cx);
        }
        let text = c.text.read(cx).value().trim().to_string();
        if c.busy || c.opening || text.is_empty() {
            return;
        }
        match c.purpose.clone() {
            Purpose::New => match self.client.add(vec![], &text, self.adding_for.clone().filter(|p| *p != self.state.me.id).map(groschen_model::Change::Person).into_iter().collect()) {
                Ok(id) => {
                    self.leave_compose(window, cx);
                    self.show_new(id, window, cx);
                }
                // stays open, so that nothing typed is lost
                Err(e) => self.say(e.to_string(), cx),
            },
            Purpose::Add(receipt) => {
                if self.act(Action::Say { receipt, text }, cx) {
                    self.leave_compose(window, cx);
                    self.refresh(window, cx);
                }
            }
            Purpose::Ask => {
                self.leave_compose(window, cx);
                self.ask_spoken(text, window, cx);
            }
            Purpose::TripQuestion(trip) | Purpose::RejectTrip(trip) => {
                let status = if matches!(c.purpose, Purpose::RejectTrip(_)) { Status::Rejected } else { Status::Question };
                if self.act(Action::SetTripStatus { trip, status, text }, cx) {
                    self.leave_compose(window, cx);
                    self.refresh(window, cx);
                }
            }
            Purpose::Question(ids) | Purpose::Reject(ids) => {
                let status = if matches!(c.purpose, Purpose::Reject(_)) { Status::Rejected } else { Status::Question };
                let mut sent = true;
                for receipt in ids {
                    sent &= self.act(Action::SetStatus { receipt, status, text: text.clone() }, cx);
                }
                if sent {
                    self.leave_compose(window, cx);
                }
                self.refresh(window, cx);
            }
        }
    }

    pub fn render_compose(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let c = self.compose.as_ref()?;
        let t = cx.look().clone();
        let (title, send) = match &c.purpose {
            Purpose::New => ("Neuer Beleg".to_string(), "Anlegen"),
            Purpose::Add(_) => ("Ergänzen".to_string(), "Ergänzen"),
            Purpose::Question(ids) if ids.len() > 1 => (format!("Rückfrage zu {} Belegen", ids.len()), "Fragen"),
            Purpose::Question(_) | Purpose::TripQuestion(_) => ("Rückfrage".to_string(), "Fragen"),
            Purpose::Reject(ids) if ids.len() > 1 => (format!("{} Belege ablehnen", ids.len()), "Ablehnen"),
            Purpose::Reject(_) | Purpose::RejectTrip(_) => ("Ablehnen".to_string(), "Ablehnen"),
            Purpose::Ask => ("Frage diktieren".to_string(), "Fragen"),
        };
        let live = c.recorder.is_some();
        let ready = live || !(c.busy || c.opening || c.text.read(cx).value().trim().is_empty());
        let wide = f32::from(window.viewport_size().width);
        let on = c.text.read(cx).focus_handle(cx).is_focused(window);
        let left = div().flex().flex_1().min_w_0().items_center().gap(px(10.)).text_color(t.muted).map(|d| match &c.recorder {
            Some(r) => {
                let s = r.time().min(LONGEST).as_secs();
                let level = r.level();
                d.child(button("stop", Kind::Plain, cx).child(icon("stop").text_color(t.danger)).child("Fertig").on_click(cx.listener(|this, _, w, cx| this.stop_recording(false, w, cx))))
                    .child(div().w(px(64.)).h(px(3.)).rounded(px(2.)).bg(t.line_strong).child(div().h_full().rounded(px(2.)).bg(t.accent).w(relative(level))))
                    .child(div().digits().child(format!("{}:{:02}", s / 60, s % 60)))
            }
            None if c.busy || c.opening => d.child(spinner(16., t.muted)).child(if c.opening { "Mikrofon wird geöffnet" } else { "Wird zu Text" }),
            None if c.said.is_some() => d.child(button("again", Kind::Plain, cx).child(icon("arrow-clockwise")).child("Erneut versuchen").on_click(cx.listener(|this, _, w, cx| this.understand(false, w, cx)))),
            None => d.when(self.state.dictation, |d| d.child(button("dictate", Kind::Plain, cx).child(icon("microphone")).child("Diktieren").on_click(cx.listener(|this, _, w, cx| this.start_recording(w, cx))))),
        });
        Some(
            deferred(
                div().id("compose-back").absolute().inset_0().occlude().bg(t.dim).flex().flex_col().items_center().pt(px(TITLE_BAR + 56.)).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, w, cx| {
                        // a slip beside it must not cost the text
                        if this.compose.as_ref().is_some_and(|c| c.recorder.is_none() && !c.busy && c.text.read(cx).value().trim().is_empty()) {
                            this.leave_compose(w, cx);
                        }
                    }),
                )
                .child(
                    floating(cx)
                        .id("compose")
                        .key_context("Compose")
                        .occlude()
                        .on_action(cx.listener(|this, _: &Send, w, cx| this.send_compose(w, cx)))
                        .on_action(cx.listener(|this, _: &Leave, w, cx| this.leave_compose(w, cx)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .w(px(520f32.min(wide - 32.)))
                        .p(px(EDGE))
                        .gap(px(12.))
                        .child(div().title().child(title))
                        .child(box_shell("compose-text", on, cx).h_auto().py(px(6.)).child(div().flex_1().min_w_0().child(textarea(&c.text).appearance(false).readonly(live || c.busy).p_0().body())))
                        .when_some(c.problem.clone(), |d, p| d.child(div().text_color(t.danger).child(p)))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(left)
                                .child(button("compose-leave", Kind::Quiet, cx).child("Abbrechen").on_click(cx.listener(|this, _, w, cx| this.leave_compose(w, cx))))
                                .child(disabled(button("compose-send", Kind::Primary, cx), !ready).child(send).on_click(cx.listener(|this, _, w, cx| this.send_compose(w, cx)))),
                        ),
                ),
            )
            .with_priority(3),
        )
    }
}

#[cfg(test)]
mod tests {
    #[::core::prelude::v1::test]
    fn dictated_goes_after_what_was_typed() {
        let j = super::join;
        assert_eq!((j("", " Taxi "), j("Taxi, ", "bar"), j("Taxi\n", "")), ("Taxi".into(), "Taxi, bar".into(), "Taxi".into()));
    }
}
