//! Before there are any receipts: the code of the company or of one's own device, and waiting to be let in.

use crate::desk::Desk;
use crate::theme::{EDGE, Look as _, Type as _};
use crate::ui::*;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::{Client, Standing};

pub struct Connect {
    pub code: Entity<InputState>,
    pub name: Entity<InputState>,
    busy: bool,
    problem: Option<String>,
    /// What the admin sees as well, while one waits.
    number: String,
    _subs: Vec<Subscription>,
}

impl Connect {
    pub fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let code = cx.new(|cx| InputState::new(window, cx).placeholder("GR1-…"));
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Vor- und Nachname"));
        let subs = [&code, &name]
            .map(|i| {
                cx.subscribe_in(i, window, |this, _, e: &InputEvent, w, cx| match e {
                    InputEvent::PressEnter { .. } => this.join(w, cx),
                    InputEvent::Change => {
                        this.connect.problem = None;
                        cx.notify();
                    }
                    _ => cx.notify(),
                })
            })
            .into();
        Self { code, name, busy: false, problem: None, number: String::new(), _subs: subs }
    }
}

/// What is gone for good when this device goes elsewhere.
pub fn lost(n: usize) -> String {
    match n {
        1 => "Eine Änderung ist noch nicht übertragen und geht verloren.".into(),
        n => format!("Änderungen an {n} Belegen oder Reisen sind noch nicht übertragen und gehen verloren."),
    }
}

/// On a device that was removed: it can still send them when the same company lets it in again.
fn waiting(n: usize) -> String {
    match n {
        1 => "Eine Änderung ist noch nicht übertragen. Mit einem Code derselben Firma wird sie gesendet.".into(),
        n => format!("Änderungen an {n} Belegen oder Reisen sind noch nicht übertragen. Mit einem Code derselben Firma werden sie gesendet."),
    }
}

impl Desk {
    /// A link somebody clicked.
    pub fn take_link(&mut self, link: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.standing == Standing::Ready {
            return self.say("Dieses Gerät ist schon verbunden.", cx);
        }
        self.connect.code.update(cx, |i, cx| i.set_value(link.to_string(), window, cx));
        cx.notify();
    }

    /// The key it comes from is not read again for every frame.
    pub fn note_number(&mut self) {
        let waits = self.state.standing == Standing::Waiting;
        if waits == self.connect.number.is_empty() {
            self.connect.number = if waits { self.client.check_number() } else { String::new() };
        }
    }

    fn join(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (code, name) = (self.connect.code.read(cx).value().trim().to_string(), self.connect.name.read(cx).value().trim().to_string());
        let Some(info) = Client::look_at_code(&code) else {
            self.connect.problem = Some(if code.is_empty() { "Bitte den Code einfügen." } else { "Dieser Code ist unvollständig oder nicht von Groschen." }.into());
            return cx.notify();
        };
        if info.company && name.is_empty() {
            self.connect.problem = Some("Bitte den Namen eingeben.".into());
            self.connect.name.update(cx, |i, cx| i.focus(window, cx));
            return cx.notify();
        }
        if self.connect.busy {
            return;
        }
        match self.client.lost_with(&code) {
            0 => self.join_now(code, name, window, cx),
            n => self.confirm("Mit einem anderen Server verbinden?", lost(n), "Verbinden", move |this, w, cx| this.join_now(code.clone(), name.clone(), w, cx), window, cx),
        }
    }

    fn join_now(&mut self, code: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.connect.busy = true;
        cx.notify();
        let client = self.client.clone();
        cx.spawn_in(window, async move |this, cx| {
            let done = client.join(&code, &name).await;
            this.update_in(cx, |this, w, cx| {
                this.connect.busy = false;
                if done.is_ok() {
                    // it is used up, or belongs to a company this device may leave one day
                    this.connect.code.update(cx, |i, cx| i.set_value("", w, cx));
                }
                this.connect.problem = done.err().map(|e| e.to_string());
                this.refresh(w, cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn render_connect(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let c = &self.connect;
        let page = div().flex().flex_1().min_h_0().w_full().bg(t.surface).items_center().justify_center().p(px(EDGE));
        let column = || div().flex().flex_col().w(px(360.)).gap(px(16.));
        match self.state.standing {
            Standing::Waiting => page.child(
                column()
                    .child(div().title().child("Warten auf Freigabe"))
                    .child(div().text_color(t.muted).child(if self.state.company.is_empty() { "Ein Admin muss dich noch bestätigen.".to_string() } else { format!("Ein Admin von {} muss dich noch bestätigen.", self.state.company) }))
                    .when(!c.number.is_empty(), |d| d.child(div().flex().flex_col().gap(px(2.)).px(px(14.)).py(px(12.)).rounded(px(8.)).border_1().border_color(t.line).bg(t.card).child(div().figure().digits().child(c.number.clone())).child(div().text_color(t.muted).child("An dieser Nummer erkennt der Admin dein Gerät."))))
                    .child(div().flex().child(button("other-code", Kind::Plain, cx).child("Anderer Code").on_click(cx.listener(|this, _, w, cx| this.other_code(w, cx))))),
            ),
            Standing::Blocked => page.child(column().child(div().title().child("Zugang gesperrt")).child(div().text_color(t.muted).child("Ein Admin hat diesen Zugang gesperrt.")).child(div().flex().child(button("other-code", Kind::Plain, cx).child("Anderer Code").on_click(cx.listener(|this, _, w, cx| this.other_code(w, cx)))))),
            _ => {
                // one's own device knows the name already
                let company = Client::look_at_code(&c.code.read(cx).value()).is_some_and(|i| i.company);
                let field = |id: &'static str, label: &'static str, i: &Entity<InputState>| {
                    let on = i.read(cx).focus_handle(cx).is_focused(window);
                    div().flex().flex_col().gap(px(5.)).child(div().text_color(t.muted).child(label)).child(box_shell(id, on, cx).h(px(34.)).child(div().flex_1().min_w_0().child(input(i).appearance(false).px_0().body().aria_label(label))))
                };
                page.child(
                    column()
                        .child(div().flex().items_center().gap(px(12.)).child(img("app/icon.svg").size(px(36.))).child(div().title().child("Mit der Firma verbinden")))
                        .child(field("code", "Code", &c.code))
                        .when(company, |d| d.child(field("name", "Name", &c.name)))
                        .when(!self.state.unsent.is_empty(), |d| d.child(div().text_color(t.warn).child(waiting(self.state.unsent.len()))))
                        .when_some(c.problem.clone(), |d, p| d.child(div().text_color(t.danger).child(p)))
                        .child(div().flex().items_center().gap(px(10.)).child(disabled(button("join", Kind::Primary, cx).h(px(36.)).px(px(18.)).child("Verbinden").on_click(cx.listener(|this, _, w, cx| this.join(w, cx))), c.busy)).when(c.busy, |d| d.child(spinner(16., t.muted))))
                        .child(div().small().text_color(t.muted).child("Den Code gibt dir ein Admin. Mit einem eigenen zweiten Gerät zeigt ihn das erste in den Einstellungen.")),
                )
            }
        }
    }

    /// Another code means starting over, which also deletes what was not sent.
    pub fn other_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.state.unsent.len() {
            0 => self.leave(window, cx),
            n => self.confirm("Einen anderen Code verwenden?", lost(n), "Löschen", |this, w, cx| this.leave(w, cx), window, cx),
        }
    }

    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn_in(window, async move |this, cx| {
            let done = client.leave().await;
            this.update_in(cx, |this, w, cx| {
                if let Err(e) = done {
                    this.say(e.to_string(), cx);
                }
                // whoever comes next has to show who they are
                this.prefs.confirmed = None;
                this.prefs.save();
                this.refresh(w, cx);
            })
            .ok();
        })
        .detach();
    }
}
