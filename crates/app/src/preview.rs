//! The app with made-up receipts, for screenshots and for trying it out without a server.
//!
//! `GROSCHEN_DEMO=person|admin` turns it on; then `GROSCHEN_THEME=light|dark`, `GROSCHEN_SIZE=1360x860` and
//! `GROSCHEN_VIEW` choose what is to be seen. With the view `fill` the server has no AI.

use crate::desk::Desk;
use crate::settings::Part;
use crate::theme::Choice;
use gpui_kit::*;
use groschen_client::{Standing, State};
use groschen_intake::Incoming;
use std::sync::Arc;

/// Made up.
const INVOICE: &str = include_str!("../assets/beispiel-rechnung.xml");

#[derive(Clone, Debug, Default)]
pub struct Preview {
    /// Whether as an admin.
    pub demo: Option<bool>,
    pub theme: Option<Choice>,
    pub size: Option<(f32, f32)>,
    pub view: String,
}

impl Preview {
    pub fn from_env() -> Self {
        let get = |n: &str| std::env::var(n).unwrap_or_default();
        Self {
            demo: match get("GROSCHEN_DEMO").as_str() {
                "person" => Some(false),
                "admin" => Some(true),
                _ => None,
            },
            theme: match get("GROSCHEN_THEME").as_str() {
                "light" => Some(Choice::Light),
                "dark" => Some(Choice::Dark),
                _ => None,
            },
            size: get("GROSCHEN_SIZE").split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))),
            view: get("GROSCHEN_VIEW"),
        }
    }

    pub fn apply(&self, d: &mut Desk, window: &mut Window, cx: &mut Context<Desk>) {
        if self.demo.is_none() {
            return;
        }
        let standing = |s| Some(State { standing: s, company: "Muster GmbH".into(), ..Default::default() });
        let other = match self.view.as_str() {
            "connect" => standing(Standing::New),
            "waiting" => standing(Standing::Waiting),
            "blocked" => standing(Standing::Blocked),
            "removed" => Some(State { unsent: ["a", "b"].map(String::from).into(), ..Default::default() }),
            "empty" => Some(State { receipts: vec![], trips: vec![], ..(*d.state).clone() }),
            _ => None,
        };
        if let Some(s) = other {
            (d.state, d.posed) = (Arc::new(s), true);
            d.open = None;
            d.note_number();
            d.arrange(cx);
        }
        match self.view.as_str() {
            "home" => d.go(crate::desk::Page::Home, window, cx),
            "palette" => {
                d.go(crate::desk::Page::Home, window, cx);
                d.open_palette(window, cx);
            }
            "review" => d.start_review(window, cx),
            "folded" => {
                d.prefs.folded = true;
                cx.notify();
            }
            "add" => d.open_add(window, cx),
            "trip-list" => {
                let id = d.state.trips.iter().max_by_key(|t| d.state.receipts.iter().filter(|r| r.fields.trip == t.id).count()).map(|t| t.id.clone());
                d.go_place(crate::list::Place::Trip(id.unwrap_or_default()), window, cx);
            }
            "filter" => d.list.filter_open = true,
            "compose" => d.compose(crate::compose::Purpose::New, true, window, cx),
            "trip" => d.go(crate::desk::Page::Trips, window, cx),
            "people" => d.go(crate::desk::Page::People, window, cx),
            "ask" => d.go(crate::desk::Page::Ask, window, cx),
            "told" => {
                d.go(crate::desk::Page::Ask, window, cx);
                d.ask.text.update(cx, |t, cx| t.set_value("Was ist noch nicht geprüft?", window, cx));
                d.send_question(window, cx);
            }
            "month-end" => d.go(crate::desk::Page::MonthEnd, window, cx),
            "add-for" => {
                let ben = d.state.people.iter().find(|p| p.id != d.state.me.id).map(|p| p.id.clone());
                d.open_add_for(ben, window, cx);
            }
            "payouts" => d.go(crate::desk::Page::Payouts, window, cx),
            "paid" => {
                if let Some(p) = d.paid().first().map(|p| p.id.clone()) {
                    d.go_to_payout(crate::payouts::Chosen::Paid(p), window, cx);
                }
            }
            "person" => {
                d.people.choose(d.state.me.id.clone());
                d.go(crate::desk::Page::People, window, cx);
            }
            "invite" => d.open_invite(window, cx),
            "invited" => d.invite(None, "Emma Muster".into(), window, cx),
            "reject" => {
                d.open(d.state.receipts.iter().find(|r| r.status == groschen_model::Status::Open).map(|r| r.id.clone()), window, cx);
                if let Some(id) = d.open.clone() {
                    d.compose(crate::compose::Purpose::Reject(vec![id]), false, window, cx);
                }
            }
            "rejected" => {
                if let Some(receipt) = d.state.receipts.iter().find(|r| r.status == groschen_model::Status::Open).map(|r| r.id.clone()) {
                    d.act(groschen_model::Action::SetStatus { receipt: receipt.clone(), status: groschen_model::Status::Rejected, text: "Das Frühstück war im Hotelpreis enthalten.".into() }, cx);
                    d.open(Some(receipt), window, cx);
                }
            }
            "lists" => d.go(crate::desk::Page::Lists, window, cx),
            "rates" => d.go(crate::desk::Page::Rates, window, cx),
            "rate" => {
                d.go(crate::desk::Page::Rates, window, cx);
                d.open_rate(crate::rates::Open::Known("FR".into(), chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap_or_default()), window, cx);
            }
            "settings" => d.open_settings(Part::General, window, cx),
            "find" => {
                d.open_settings(Part::General, window, cx);
                d.look_for_setting("modell", window, cx);
            }
            "look" => d.open_settings(Part::Look, window, cx),
            "large" => {
                d.prefs.letters = crate::prefs::Letters::Large;
                d.apply_theme(window, cx);
                d.go(crate::desk::Page::Home, window, cx);
            }
            "large-list" => {
                d.prefs.letters = crate::prefs::Letters::Large;
                d.apply_theme(window, cx);
                d.open(d.listed().first().cloned(), window, cx);
            }
            "busy" => {
                d.go(crate::desk::Page::Home, window, cx);
                d.preparing = 2;
            }
            "access" => d.open_settings(Part::Access, window, cx),
            "devices" => d.open_settings(Part::Devices, window, cx),
            "ai" => d.open_settings(Part::Ai, window, cx),
            "storage" => d.open_settings(Part::Storage, window, cx),
            "company" => d.open_settings(Part::Company, window, cx),
            "keys" => d.open_settings(Part::Keys, window, cx),
            "about" => d.open_settings(Part::About, window, cx),
            "export" => d.export_list(window, cx),
            "several" => {
                d.list.picked = d.listed().into_iter().skip(1).take(4).collect();
                cx.notify();
            }
            "fill" => {
                let id = d.state.receipts.iter().find(|r| r.is_to_fill()).map(|r| r.id.clone());
                d.open(id, window, cx);
                d.start_filling(window, cx);
            }
            "drop" => {
                d.open(d.listed().first().cloned(), window, cx);
                (d.hover, d.posed) = (Some(crate::add::Hover { receipt: d.open.clone() }), true);
            }
            "invoice" => d.take_in(vec![Incoming::Data { name: "Rechnung 2027-118.xml".into(), data: INVOICE.into() }], None, window, cx),
            "question" | "foreign" | "doubt" => {
                let want = self.view.clone();
                let found = d.state.receipts.iter().find(|r| match want.as_str() {
                    "question" => !r.question.is_empty(),
                    "foreign" => r.is_foreign(),
                    _ => r.doubts().next().is_some(),
                });
                let id = found.map(|r| r.id.clone());
                d.open(id, window, cx);
            }
            _ => {}
        }
    }
}
