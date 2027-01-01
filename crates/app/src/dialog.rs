//! Small windows inside the window: a question before something that cannot be undone, and a code to scan.

use crate::compose::Leave;
use crate::desk::Desk;
use crate::theme::{EDGE, Look as _, TITLE_BAR, Type as _, alpha};
use crate::ui::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use qrcode::{Color, EcLevel, QrCode};
use std::rc::Rc;
use std::time::{Duration, Instant};

type Run = Rc<dyn Fn(&mut Desk, &mut Window, &mut Context<Desk>)>;

pub struct Dialog {
    what: What,
    pub focus: FocusHandle,
    back: Option<FocusHandle>,
}

enum What {
    Confirm { title: String, text: String, yes: &'static str, run: Run },
    Code { title: String, text: &'static str, code: String, until: Option<Instant> },
}

/// Everything behind a dialog: dimmed, and a click on it is `leave`.
pub fn backdrop(id: &'static str, cx: &App) -> Stateful<Div> {
    div().id(id).absolute().inset_0().occlude().bg(alpha(cx.look().shadow, 0.28)).flex().flex_col().items_center().pt(px(TITLE_BAR + 56.))
}

impl Desk {
    fn show_dialog(&mut self, what: What, window: &mut Window, cx: &mut Context<Self>) {
        let (back, focus) = (window.focused(cx), cx.focus_handle());
        window.focus(&focus, cx);
        self.dialog = Some(Dialog { what, focus, back });
        cx.notify();
    }

    pub fn confirm(&mut self, title: impl Into<String>, text: impl Into<String>, yes: &'static str, run: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static, window: &mut Window, cx: &mut Context<Self>) {
        self.show_dialog(What::Confirm { title: title.into(), text: text.into(), yes, run: Rc::new(run) }, window, cx);
    }

    /// `seconds`: how long it is valid.
    pub fn show_code(&mut self, title: impl Into<String>, text: &'static str, code: String, seconds: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        self.show_dialog(What::Code { title: title.into(), text, code, until: seconds.map(|s| Instant::now() + Duration::from_secs(s)) }, window, cx);
        if seconds.is_none() {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let there = this.update(cx, |this, cx| {
                    cx.notify();
                    matches!(this.dialog, Some(Dialog { what: What::Code { until: Some(_), .. }, .. }))
                });
                if !there.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    pub fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(d) = self.dialog.take() {
            window.focus(&d.back.unwrap_or(self.focus.clone()), cx);
            cx.notify();
        }
    }

    fn accept_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let run = match self.dialog.as_ref().map(|d| &d.what) {
            Some(What::Confirm { run, .. }) => Some(run.clone()),
            _ => None,
        };
        self.close_dialog(window, cx);
        if let Some(run) = run {
            run(self, window, cx);
        }
    }

    pub fn render_dialog(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let d = self.dialog.as_ref()?;
        let t = cx.look().clone();
        let wide = f32::from(window.viewport_size().width);
        let body = |w: f32| div().flex().flex_col().gap(px(12.)).w(px(w.min(wide - 64.)));
        let foot = || div().flex().items_center().justify_end().gap(px(8.)).pt(px(4.));
        let body = match &d.what {
            What::Confirm { title, text, yes, .. } => body(400.).child(div().title().child(title.clone())).child(div().text_color(t.muted).child(text.clone())).child(
                foot()
                    .child(button("dialog-no", Kind::Quiet, cx).child("Abbrechen").on_click(cx.listener(|this, _, w, cx| this.close_dialog(w, cx))))
                    .child(button("dialog-yes", Kind::Danger, cx).child(*yes).on_click(cx.listener(|this, _, w, cx| this.accept_dialog(w, cx)))),
            ),
            What::Code { title, text, code, until } => {
                let left = until.map(|u| u.saturating_duration_since(Instant::now()).as_secs());
                let over = left == Some(0);
                let copy = code.clone();
                body(320.)
                    .child(div().title().child(title.clone()))
                    .child(div().text_color(t.muted).child(*text))
                    .child(div().flex().justify_center().py(px(4.)).when(over, |d| d.opacity(0.15)).child(qr(code, 240.)))
                    .child(
                        foot()
                            .child(div().flex_1().text_color(if over { t.warn } else { t.muted }).digits().children(left.map(|s| if over { "Abgelaufen".to_string() } else { format!("Noch {}:{:02}", s / 60, s % 60) })))
                            .when(!over, |d| {
                                d.child(button("dialog-copy", Kind::Plain, cx).child(icon("copy")).child("Kopieren").on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                                    this.say("Code kopiert", cx);
                                })))
                            })
                            .child(button("dialog-done", Kind::Primary, cx).child("Fertig").on_click(cx.listener(|this, _, w, cx| this.close_dialog(w, cx)))),
                    )
            }
        };
        Some(
            deferred(
                backdrop("dialog-back", cx).on_mouse_down(MouseButton::Left, cx.listener(|this, _, w, cx| this.close_dialog(w, cx))).child(
                    floating(cx)
                        .id("dialog")
                        .key_context("Dialog")
                        .track_focus(&d.focus)
                        .occlude()
                        .p(px(EDGE))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_action(cx.listener(|this, _: &Leave, w, cx| this.close_dialog(w, cx)))
                        .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| match e.keystroke.key.as_str() {
                            // not when a button has the keyboard, which then presses itself
                            "enter" if this.dialog.as_ref().is_some_and(|d| d.focus.is_focused(w)) => {
                                cx.stop_propagation();
                                this.accept_dialog(w, cx);
                            }
                            _ => {}
                        }))
                        .child(body),
                ),
            )
            .with_priority(3),
        )
    }
}

/// Always dark on light, because some cameras cannot read it the other way round.
fn qr(text: &str, side: f32) -> impl IntoElement + use<> {
    let code = QrCode::with_error_correction_level(text, EcLevel::L).ok().map(|q| (q.width(), q.to_colors()));
    div().p(px(16.)).rounded(px(6.)).bg(white()).child(
        canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                let Some((n, colors)) = code else { return };
                // whole pixels, or hairlines appear between the modules
                let scale = window.scale_factor();
                let module = (side * scale / n as f32).floor().max(1.) / scale;
                let edge = px((side - module * n as f32) / 2.);
                for (i, _) in colors.iter().enumerate().filter(|(_, c)| **c == Color::Dark) {
                    let at = b.origin + point(edge + px((i % n) as f32 * module), edge + px((i / n) as f32 * module));
                    window.paint_quad(fill(Bounds::new(at, size(px(module), px(module))), black()));
                }
            },
        )
        .size(px(side)),
    )
}
