//! Small windows inside the window: a question before something that cannot be undone, and a code to scan.

use crate::compose::{Leave, Purpose};
use crate::desk::Desk;
use crate::popup::Choice;
use crate::theme::{BAR, EDGE, Look as _, TITLE_BAR, Type as _, glide};
use crate::ui::*;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use qrcode::{Color, EcLevel, QrCode};
use std::rc::Rc;
use std::time::{Duration, Instant};

const DAY: u64 = 24 * 3600;

type Run = Rc<dyn Fn(&mut Desk, &mut Window, &mut Context<Desk>)>;

pub struct Dialog {
    what: What,
    pub focus: FocusHandle,
    back: Option<FocusHandle>,
}

#[cfg(test)]
impl Dialog {
    pub fn is_code(&self) -> bool {
        matches!(self.what, What::Code { .. })
    }
}

enum What {
    /// Where a new receipt comes from.
    Add,
    Confirm { title: String, text: String, yes: &'static str, run: Run },
    /// Who is to come, by name.
    Invite { name: Entity<InputState>, _sub: Subscription },
    Code { title: String, text: &'static str, code: String, until: Option<Instant> },
    /// To be kept, not scanned.
    Secret { title: &'static str, text: &'static str, secret: String },
}

/// Everything behind a dialog: dimmed, and a click on it is `leave`.
pub fn backdrop(id: &'static str, cx: &App) -> Stateful<Div> {
    div().id(id).absolute().inset_0().occlude().bg(cx.look().dim).flex().flex_col().items_center().pt(px(TITLE_BAR + 56.))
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

    pub fn show_secret(&mut self, title: &'static str, text: &'static str, secret: String, window: &mut Window, cx: &mut Context<Self>) {
        self.show_dialog(What::Secret { title, text, secret }, window, cx);
    }

    /// An invitation for one person; the code for everybody is one click further.
    pub fn open_invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Vor- und Nachname"));
        let sub = cx.subscribe_in(&name, window, |this, _, e: &InputEvent, w, cx| match e {
            InputEvent::PressEnter { .. } => this.accept_dialog(w, cx),
            _ => cx.notify(),
        });
        self.show_dialog(What::Invite { name: name.clone(), _sub: sub }, window, cx);
        name.update(cx, |i, cx| i.focus(window, cx));
    }

    pub fn open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() {
            self.show_dialog(What::Add, window, cx);
        }
    }

    /// Admins: for somebody who does not do it themselves.
    pub fn open_add_for(&mut self, person: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_add(window, cx);
        self.adding_for = person;
    }

    /// On to the next step of adding, without forgetting for whom.
    pub fn go_on_adding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let whose = self.adding_for.take();
        self.close_dialog(window, cx);
        self.adding_for = whose;
    }

    pub fn is_adding(&self) -> bool {
        matches!(self.dialog, Some(Dialog { what: What::Add, .. }))
    }

    /// The files have come.
    pub fn close_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_adding() {
            self.close_dialog(window, cx);
        }
    }

    pub fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(d) = self.dialog.take() {
            self.adding_for = None;
            window.focus(&d.back.unwrap_or(self.focus.clone()), cx);
            cx.notify();
        }
    }

    fn accept_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let run = match self.dialog.as_ref().map(|d| &d.what) {
            Some(What::Confirm { run, .. }) => Some(run.clone()),
            Some(What::Add) => {
                self.go_on_adding(window, cx);
                return self.choose_files(window, cx);
            }
            Some(What::Invite { name, .. }) => {
                let name = name.read(cx).value().trim().to_string();
                if !name.is_empty() {
                    self.close_dialog(window, cx);
                    self.invite(None, name, window, cx);
                }
                return;
            }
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
        let adds = matches!(d.what, What::Add);
        let body = match &d.what {
            What::Add => div()
                .flex()
                .flex_col()
                .w(px(480f32.min(wide - 32.)))
                .child(div().flex().h(px(BAR)).items_center().pl(px(EDGE)).pr(px(14.)).border_b_1().border_color(t.line).child(div().title().child(if self.state.me.admin && self.state.all { "Neuer Beleg für" } else { "Neuer Beleg" })).child(div().flex_1().min_w_0().flex().pl(px(6.)).when(self.state.me.admin && self.state.all, |d| {
                    let whose = self.adding_for.clone().unwrap_or(self.state.me.id.clone());
                    d.child(div().w(px(200.)).child(self.select_field("add-for", "Für", self.state.person_name(&whose).to_string(), true, move |this, w, cx| {
                        let all = this.state.people.iter().filter(|p| p.access == groschen_model::Access::Active).map(|p| Choice::new(&p.id, &p.name)).collect();
                        this.choose("add-for", all, &whose, false, |this, v, _, cx| {
                            this.adding_for = Some(v.into());
                            cx.notify();
                        }, w, cx)
                    }, cx)))
                })).child(icon_button("dialog-close", "x", "Schließen (Esc)", cx).on_click(cx.listener(|this, _, w, cx| this.close_dialog(w, cx)))))
                .child(
                    div()
                        .id("drop-here")
                        .flex()
                        .flex_col()
                        .mx(px(EDGE))
                        .my(px(20.))
                        .h(px(170.))
                        .items_center()
                        .justify_center()
                        .text_center()
                        .rounded(px(8.))
                        .border_1()
                        .border_dashed()
                        .border_color(t.line_strong)
                        .bg(t.hover)
                        .text_color(t.muted)
                        .cursor_pointer()
                        .hover(|s| s.border_color(t.accent).bg(t.good_soft))
                        .child(icon("receipt").size(px(28.)))
                        .child(div().pt(px(10.)).strong().text_color(t.ink).child("Belege hierher ziehen"))
                        .child("Foto oder PDF, auch mehrere auf einmal")
                        .on_click(cx.listener(|this, _, w, cx| this.accept_dialog(w, cx))),
                )
                .child(
                    div()
                        .flex()
                        .h(px(BAR))
                        .items_center()
                        .gap(px(8.))
                        .px(px(EDGE))
                        .border_t_1()
                        .border_color(t.line)
                        .child(button("by-hand", Kind::Plain, cx).child("Ohne Beleg eintragen").on_click(cx.listener(|this, _, w, cx| {
                            this.go_on_adding(w, cx);
                            this.add_by_hand(w, cx);
                        })))
                        .when(self.state.dictation, |d| {
                            d.child(button("by-voice", Kind::Plain, cx).child(icon("microphone")).child("Diktieren").tip(if cfg!(target_os = "macos") { "⌘D" } else { "Strg+D" }).on_click(cx.listener(|this, _, w, cx| {
                                this.go_on_adding(w, cx);
                                this.compose(Purpose::New, true, w, cx);
                            })))
                        })
                        .child(div().flex_1())
                        .child(button("by-file", Kind::Primary, cx).child("Datei wählen").on_click(cx.listener(|this, _, w, cx| this.accept_dialog(w, cx)))),
                ),
            What::Invite { name, .. } => {
                let on = name.read(cx).focus_handle(cx).is_focused(window);
                let none = name.read(cx).value().trim().is_empty();
                body(400.)
                    .child(div().title().child("Person einladen"))
                    .child(box_shell("invite-name", on, cx).h(px(34.)).child(div().flex_1().min_w_0().child(input(name).appearance(false).px_0().body().aria_label("Name"))))
                    .child(div().text_color(t.muted).child("Der Code gilt nur für diese Person, einmal und sieben Tage lang. Sie ist damit sofort dabei."))
                    .child(
                        foot()
                            .child(button("team-code", Kind::Quiet, cx).ml(px(-12.)).child("Firmencode zeigen").tip("Für mehrere auf einmal. Wer ihn benutzt, wartet auf die Freigabe.").on_click(cx.listener(|this, _, w, cx| {
                                this.close_dialog(w, cx);
                                this.show_team_code(w, cx);
                            })))
                            .child(div().flex_1())
                            .child(button("dialog-no", Kind::Quiet, cx).child("Abbrechen").on_click(cx.listener(|this, _, w, cx| this.close_dialog(w, cx))))
                            .child(disabled(button("dialog-yes", Kind::Primary, cx), none).child("Code erstellen").on_click(cx.listener(|this, _, w, cx| this.accept_dialog(w, cx)))),
                    )
            }
            What::Confirm { title, text, yes, .. } => body(400.).child(div().title().child(title.clone())).child(div().text_color(t.muted).child(text.clone())).child(
                foot()
                    .child(button("dialog-no", Kind::Quiet, cx).child("Abbrechen").on_click(cx.listener(|this, _, w, cx| this.close_dialog(w, cx))))
                    .child(button("dialog-yes", Kind::Danger, cx).child(*yes).on_click(cx.listener(|this, _, w, cx| this.accept_dialog(w, cx)))),
            ),
            What::Secret { title, text, secret } => {
                let copy = secret.clone();
                body(440.)
                    .child(div().title().child(*title))
                    .child(div().text_color(t.muted).child(*text))
                    .child(div().p(px(14.)).rounded(px(8.)).border_1().border_color(t.line).bg(t.card).font_family(crate::theme::MONO).small().child(secret.clone()))
                    .child(
                        foot()
                            .child(button("dialog-copy", Kind::Plain, cx).child(icon("copy")).child("Kopieren").on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                                this.say("Schlüssel kopiert", cx);
                            })))
                            .child(button("dialog-done", Kind::Primary, cx).child("Fertig").on_click(cx.listener(|this, _, w, cx| this.close_dialog(w, cx)))),
                    )
            }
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
                            .child(div().flex_1().text_color(if over { t.warn } else { t.muted }).digits().children(left.map(|s| match s {
                                0 => "Abgelaufen".to_string(),
                                s if s >= DAY => format!("{} Tage gültig", s.div_ceil(DAY)),
                                s => format!("Noch {}:{:02}", s / 60, s % 60),
                            })))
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
                        .when(!adds, |d| d.p(px(EDGE)))
                        .on_drop(cx.listener(|this, p: &ExternalPaths, w, cx| {
                            let files = p.paths().iter().cloned().map(groschen_intake::Incoming::Path).collect();
                            this.drop_files(w.mouse_position().x.into(), files, w, cx);
                        }))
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
                        .child(body)
                        .with_animation("dialog-in", Animation::new(Duration::from_millis(180)).with_easing(glide), |d, x| d.opacity(x).mt(px(6. * (1. - x)))),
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
