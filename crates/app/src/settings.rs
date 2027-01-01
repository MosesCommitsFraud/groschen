//! This computer: the connection, one's own devices, how it looks.

use crate::desk::Desk;
use crate::people::device_row;
use crate::theme::{Choice, EDGE, Look as _, Type as _};
use crate::trips::labelled;
use crate::ui::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::link::proto::Device;

#[derive(Default)]
pub struct Settings {
    devices: Option<Vec<Device>>,
    problem: Option<String>,
}

const THEMES: [Choice; 3] = [Choice::System, Choice::Light, Choice::Dark];

impl Desk {
    pub fn load_devices(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let found = client.devices().await;
            this.update(cx, |this, cx| {
                match found {
                    Ok(d) => (this.settings.devices, this.settings.problem) = (Some(d), None),
                    Err(e) => this.settings.problem = Some(e.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn add_device(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn_in(window, async move |this, cx| {
            let code = client.new_code().await;
            this.update_in(cx, |this, w, cx| match code {
                Ok((c, seconds)) => this.show_code("Gerät hinzufügen", "Mit Groschen auf dem anderen Gerät scannen oder dort einfügen. Es zeigt dann dieselben Belege.", c, Some(seconds), w, cx),
                Err(e) => this.say(e.to_string(), cx),
            })
            .ok();
        })
        .detach();
    }

    fn remove_device(&mut self, id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let done = client.remove_device(&id).await;
            this.update(cx, |this, cx| {
                match done {
                    Ok(()) => this.say("Gerät abgemeldet", cx),
                    Err(e) => this.say(e.to_string(), cx),
                }
                this.load_devices(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Beside the version.
    fn render_update(&self, cx: &mut Context<Self>) -> Div {
        use crate::update::Update;
        let t = cx.look().clone();
        let d = div().flex().items_center().text_color(t.muted);
        match &self.update {
            Update::Looking => d.child(spinner(14., t.muted)),
            Update::Loading(v) => d.child(format!("Version {v} wird geladen")),
            Update::Ready(o, _) => d.child(button("update-now", Kind::Quiet, cx).text_color(t.accent).child(format!("Auf {} aktualisieren", o.version)).on_click(cx.listener(|this, _, w, cx| this.install_update(w, cx)))),
            u if crate::update::is_installed() => d
                .children(if let Update::Failed(e) = u { Some(e.clone()) } else { None })
                .child(icon_button("update-look", "arrow-clockwise", "Nach Updates suchen", cx).on_click(cx.listener(|this, _, w, cx| this.look_for_update(w, cx)))),
            _ => d,
        }
    }

    pub fn render_settings(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let (me, now) = (cx.entity(), self.now());
        let section = || div().flex().flex_col().gap(px(4.)).px(px(EDGE)).py(px(16.)).w_full().max_w(px(600.));
        let text = |s: String| div().min_h(px(30.)).flex().items_center().px(px(10.)).child(s);
        let theme = THEMES.iter().position(|c| *c == self.prefs.theme).unwrap_or(0);
        let themes = segments("theme", &["Wie das System", "Hell", "Dunkel"], theme, move |i, w, cx| me.update(cx, |this, cx| {
            this.prefs.theme = THEMES[i];
            this.prefs.save();
            this.apply_theme(w, cx);
        }), cx);
        let connection = section()
            .child(labelled("Firma", text(self.state.company.clone()), cx))
            .child(labelled("Name", text(self.state.me.name.clone()), cx))
            .child(labelled("Server", text(if self.state.online { "Verbunden" } else { "Nicht erreichbar" }.into()), cx))
            .child(labelled("Darstellung", div().flex().child(themes), cx))
            .when(self.state.me.admin, |d| {
                let tick = div().id("confirm-all").flex().min_h(px(30.)).px(px(9.)).gap(px(8.)).items_center().rounded(px(6.)).border_1().border_color(transparent_black()).cursor_pointer().tab_index(0).focus_visible(|s| s.border_color(t.accent));
                d.child(labelled("Alle Belege", tick.child(checkbox(self.prefs.confirm_all, cx)).child(if cfg!(target_os = "macos") { "Nur nach Touch ID zeigen" } else { "Nur nach Windows Hello zeigen" }).on_click(cx.listener(|this, _, w, cx| this.toggle_confirm(w, cx))), cx))
            });
        let add = button("add-device", Kind::Quiet, cx).mr(px(-7.)).px(px(7.)).child(icon("plus").size(px(14.))).child("Hinzufügen").on_click(cx.listener(|this, _, w, cx| this.add_device(w, cx)));
        let devices = section().child(div().flex().items_center().child(div().flex_1().strong().child("Meine Geräte")).child(add)).map(|d| match (&self.settings.devices, &self.settings.problem) {
            (Some(l), _) => d.children(l.iter().enumerate().map(|(i, x)| {
                let (id, name) = (x.id.clone(), x.name.clone());
                device_row(x, now, cx).when(!x.this, |r| {
                    r.child(icon_button(("my-device", i), "trash", "Gerät abmelden", cx).on_click(cx.listener(move |this, _, w, cx| {
                        let id = id.clone();
                        this.confirm(format!("„{name}“ abmelden?"), "Das Gerät zeigt danach keine Belege mehr. Zum Anmelden ist ein neuer Code nötig.", "Abmelden", move |this, _, cx| this.remove_device(id.clone(), cx), w, cx)
                    })))
                })
            })),
            (None, Some(p)) => d.child(div().text_color(t.muted).child(p.clone())),
            _ => d.child(div().py(px(8.)).child(spinner(16., t.muted))),
        });
        let unsent = self.state.unsent.len();
        let foot = section().child(
            div().flex().items_center().gap(px(8.)).child(div().text_color(t.muted).child(format!("Groschen {}", env!("CARGO_PKG_VERSION")))).child(self.render_update(cx)).child(div().flex_1()).child(button("disconnect", Kind::Plain, cx).child("Gerät trennen").on_click(cx.listener(move |this, _, w, cx| {
                let text = match unsent {
                    0 => "Die Belege bleiben auf dem Server und werden nur hier gelöscht.".to_string(),
                    1 => "Eine Änderung ist noch nicht übertragen und geht verloren.".into(),
                    n => format!("Änderungen an {n} Belegen oder Reisen sind noch nicht übertragen und gehen verloren."),
                };
                this.confirm("Dieses Gerät trennen?", text, "Trennen", |this, w, cx| this.leave(w, cx), w, cx)
            }))),
        );
        div().flex().flex_1().min_h_0().w_full().bg(t.surface).child(div().id("settings").size_full().overflow_y_scroll().child(connection).child(rule(cx)).child(devices).child(rule(cx)).child(foot))
    }
}
