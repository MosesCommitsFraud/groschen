//! The window used the way a person does it: with keys, in a window that is not on any screen.

use crate::desk::{self, Desk, Page};
use crate::list::{Column, Place};
use crate::payouts::Chosen;
use crate::prefs::Prefs;
use crate::theme::{Choice, Tokens, install};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, WindowAppearance, WindowBounds, WindowOptions, bounds, point, px, size};
use groschen_client::link::proto::{DeviceKind, NewDevice};
use groschen_client::{Client, Config, Observer, Standing, State};
use groschen_model::rules::{Found, take};
use groschen_model::{Change, Field, Mark, Source, Status};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

struct Bell(futures::channel::mpsc::UnboundedSender<()>);

impl Observer for Bell {
    fn changed(&self) {
        self.0.unbounded_send(()).ok();
    }
}

struct App1 {
    window: AnyWindowHandle,
    desk: Entity<Desk>,
    dir: std::path::PathBuf,
}

impl Drop for App1 {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

async fn open(cx: &mut TestAppContext, admin: bool) -> App1 {
    open_with(cx, admin, true).await
}

async fn open_with(cx: &mut TestAppContext, admin: bool, ai: bool) -> App1 {
    open_sized(cx, admin, ai, 1400.).await
}

async fn open_sized(cx: &mut TestAppContext, admin: bool, ai: bool, width: f32) -> App1 {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("groschen-ui-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let (bell, changed) = futures::channel::mpsc::unbounded();
    let config = Config { dir: dir.clone(), device: NewDevice { name: "Test".into(), kind: DeviceKind::Computer }, secrets: crate::platform::keys::store(&dir, true), observer: Arc::new(Bell(bell)) };
    let client = Client::demo(config, admin, ai).unwrap();
    let opened = cx.update(|cx| {
        gpui_kit::init(cx);
        install(Tokens::of(Choice::Light, WindowAppearance::Light), cx);
        desk::bind_keys(cx);
        crate::compose::bind_keys(cx);
        let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds(point(px(0.), px(0.)), size(px(width), px(1000.))))), ..Default::default() };
        gpui_kit::open_window(options, cx, move |window, cx| cx.new(|cx| Desk::new(client, changed, Prefs::default(), window, cx)))
    });
    let (window, desk) = opened.await.unwrap();
    let app = App1 { window, desk, dir };
    app.keys(cx, &[]);
    app
}

impl App1 {
    /// Presses keys; what begins with "=" is typed.
    fn keys(&self, cx: &mut TestAppContext, keys: &[&str]) {
        for k in keys {
            cx.update_window(self.window, |_, w, cx| match k.strip_prefix('=') {
                Some(text) => w.input(text, cx),
                None => w.press(k, cx),
            })
            .unwrap();
            cx.run_until_parked();
        }
        cx.update_window(self.window, |_, w, cx| w.render_frame(cx)).unwrap();
        cx.run_until_parked();
    }

    fn read<T>(&self, cx: &mut TestAppContext, f: impl FnOnce(&Desk) -> T) -> T {
        cx.update(|cx| f(self.desk.read(cx)))
    }

    fn open_id(&self, cx: &mut TestAppContext) -> String {
        self.read(cx, |d| d.open.clone().unwrap_or_default())
    }

    /// The receipt the keyboard is at, open or not.
    fn at(&self, cx: &mut TestAppContext) -> String {
        self.read(cx, |d| d.open.clone().or(d.list.at.clone()).unwrap_or_default())
    }

    fn show(&self, cx: &mut TestAppContext, what: &str) {
        cx.update_window(self.window, |_, w, cx| {
            self.desk.update(cx, |d, cx| {
                let id = d.state.receipts.iter().find(|r| r.title() == what).unwrap().id.clone();
                d.open(Some(id), w, cx);
                w.focus(&d.list_focus, cx);
            })
        })
        .unwrap();
        self.keys(cx, &[]);
    }
}

/// The main modifier as the tests press it.
fn main(key: &str) -> String {
    format!("{}-{key}", if cfg!(target_os = "macos") { "cmd" } else { "ctrl" })
}

#[gpui_kit::test]
async fn the_list_is_used_with_the_keyboard(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    let all = a.read(cx, |d| d.listed());
    // nothing is open until somebody opens it
    assert_eq!(a.at(cx), "");
    a.keys(cx, &["down", "down", "down"]);
    assert_eq!((a.at(cx), a.open_id(cx)), (all[2].clone(), String::new()));
    a.keys(cx, &["shift-down", "shift-down"]);
    assert_eq!(a.read(cx, |d| d.chosen_receipts()), all[2..5]);
    a.keys(cx, &["escape"]);
    assert_eq!(a.read(cx, |d| d.chosen_receipts()), all[4..5]);
    a.keys(cx, &["end", "down"]);
    assert_eq!(a.at(cx), all[all.len() - 1]);
    a.keys(cx, &["home", "up"]);
    assert_eq!(a.at(cx), all[0]);
    // the open receipt goes along with the arrows, and Esc leads back to the list
    a.keys(cx, &["enter"]);
    assert_eq!(a.open_id(cx), all[0]);
    a.keys(cx, &["down"]);
    assert_eq!(a.open_id(cx), all[1]);
    a.keys(cx, &["escape"]);
    assert_eq!((a.at(cx), a.open_id(cx)), (all[1].clone(), String::new()));
}

#[gpui_kit::test]
async fn deleting_can_be_taken_back(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    a.show(cx, "Frühstück");
    let (id, all) = (a.open_id(cx), a.read(cx, |d| d.listed()));
    let at = all.iter().position(|i| *i == id).unwrap();
    a.keys(cx, &["delete"]);
    assert!(!a.read(cx, |d| d.listed()).contains(&id));
    // the next one is open, so that one can go on
    assert_eq!(a.open_id(cx), all[at + 1]);
    a.keys(cx, &[&main("z")]);
    assert_eq!(a.read(cx, |d| d.listed()), all);
    assert_eq!(a.open_id(cx), id);
}

#[gpui_kit::test]
async fn values_are_typed_where_they_stand(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    a.show(cx, "Frühstück");
    let id = a.open_id(cx);
    let gross = |a: &App1, cx: &mut TestAppContext| a.read(cx, |d| d.state.receipt(&id).unwrap().fields.gross);
    let all = main("a");
    a.keys(cx, &["enter", &all, "=12,5", "enter"]);
    assert_eq!(gross(&a, cx), Some(1250));
    // what is no amount stays there and is not taken
    a.show(cx, "Frühstück");
    a.keys(cx, &["enter", &all, "=zwölf", "enter"]);
    assert_eq!(gross(&a, cx), Some(1250));
    assert!(a.read(cx, |d| d.form.wrong.is_some_and(|w| w.0 == Field::Gross)));
    // leaving the field that way is not forced, and Esc brings back the old one
    a.show(cx, "Frühstück");
    a.keys(cx, &["enter", "escape"]);
    assert!(a.read(cx, |d| d.form.wrong.is_none()));
    let text = cx.update(|cx| a.desk.read(cx).form.inputs[&Field::Gross].read(cx).value().to_string());
    assert_eq!(text, "12,50");
}

#[gpui_kit::test]
async fn what_is_typed_belongs_to_the_receipt_it_was_typed_for(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    a.show(cx, "Frühstück");
    let id = a.open_id(cx);
    a.keys(cx, &["enter", &main("a"), "=7,77"]);
    a.show(cx, "Druckerpapier, Textmarker, Ordner");
    let (other, first) = a.read(cx, |d| (d.open_receipt().unwrap().fields.gross, d.state.receipt(&id).unwrap().fields.gross));
    assert_eq!((first, other), (Some(777), Some(4345)));
}

#[gpui_kit::test]
async fn a_category_is_chosen_by_typing(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    a.show(cx, "Frühstück");
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.open_choice(Field::Category, w, cx))).unwrap();
    a.keys(cx, &["=porto", "enter"]);
    assert!(a.read(cx, |d| d.popup.is_none()));
    let name = a.read(cx, |d| d.state.lists.category(&d.open_receipt().unwrap().fields.category).map(str::to_string));
    assert_eq!(name.as_deref(), Some("Porto und Versand"));
}

#[gpui_kit::test]
async fn searching_narrows_and_esc_goes_back(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    let all = a.read(cx, |d| d.listed().len());
    a.keys(cx, &[&main("f"), "=linde"]);
    assert_eq!(a.read(cx, |d| d.listed().len()), 1);
    a.keys(cx, &["escape"]);
    assert_eq!(a.read(cx, |d| d.listed().len()), all);
    // back in the list, where the arrows work again
    let before = a.at(cx);
    a.keys(cx, &["down"]);
    assert_ne!(a.at(cx), before);
    // what is found is shown, wherever one was
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.go(desk::Page::Trips, w, cx))).unwrap();
    a.keys(cx, &[&main("f"), "=linde"]);
    assert_eq!(a.read(cx, |d| (d.page, d.listed().len())), (desk::Page::Receipts, 1));
}

#[gpui_kit::test]
async fn admins_check_one_after_the_other(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    a.show(cx, "Mittagessen");
    let (id, all) = (a.open_id(cx), a.read(cx, |d| d.listed()));
    a.keys(cx, &[&main("enter")]);
    assert_eq!(a.read(cx, |d| d.state.receipt(&id).unwrap().status), Status::Checked);
    let at = all.iter().position(|i| *i == id).unwrap();
    assert_eq!(a.open_id(cx), all[at + 1]);
    // somebody who is no admin cannot
    let b = open(cx, false).await;
    b.show(cx, "Frühstück");
    let id = b.open_id(cx);
    b.keys(cx, &[&main("enter")]);
    assert_eq!(b.read(cx, |d| d.state.receipt(&id).unwrap().status), Status::Open);
}

#[gpui_kit::test]
async fn several_are_assigned_and_it_can_be_taken_back(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    a.show(cx, "Frühstück");
    a.keys(cx, &["shift-down", "shift-down"]);
    let ids = a.read(cx, |d| d.chosen_receipts());
    let projects = |a: &App1, cx: &mut TestAppContext| a.read(cx, |d| ids.iter().map(|i| d.state.receipt(i).unwrap().fields.project.clone()).collect::<Vec<_>>());
    let (before, open) = (projects(&a, cx), a.read(cx, |d| ids.iter().filter(|i| d.may_edit(d.state.receipt(i).unwrap())).count()));
    assert!(ids.len() == 3 && open > 0);
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.ask_assign("project", w, cx))).unwrap();
    a.keys(cx, &["=Neubau Halle 4", "enter"]);
    assert_eq!(projects(&a, cx).iter().filter(|p| *p == "Neubau Halle 4").count(), open);
    a.keys(cx, &[&main("z")]);
    assert_eq!(projects(&a, cx), before);
}

#[gpui_kit::test]
async fn what_is_listed_is_put_together(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let a = open(cx, true).await;
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.export_list(w, cx))).unwrap();
    a.keys(cx, &["=Januar", "enter"]);
    let to = a.dir.join("zusammen");
    cx.simulate_new_path_selection(|_| Some(to.clone()));
    let file = a.dir.join("zusammen.pdf");
    for _ in 0..600 {
        cx.run_until_parked();
        if file.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(std::fs::read(&file).unwrap().starts_with(b"%PDF"));
    a.keys(cx, &["escape"]);
    assert!(a.read(cx, |d| d.export.is_none()));
}

#[gpui_kit::test]
async fn every_receipt_is_found_by_what_has_to_be_done(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    let go = |place: Place, cx: &mut TestAppContext| {
        cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.go_place(place, w, cx))).unwrap();
        a.read(cx, |d| d.listed())
    };
    let counts = a.read(cx, |d| d.place_counts());
    assert!(counts[1..].iter().all(|n| *n > 0) && counts[0] == counts[1..].iter().sum::<usize>());
    for (place, n) in Place::STATES.into_iter().zip(counts) {
        assert_eq!(go(place, cx).len(), n);
    }
    // the receipts of one person, and no longer once only the own ones are shown
    let other = a.read(cx, |d| d.state.people.iter().find(|p| p.id != d.state.me.id).unwrap().id.clone());
    let theirs = go(Place::Person(other.clone()), cx);
    assert!(!theirs.is_empty() && a.read(cx, |d| theirs.iter().all(|i| d.state.receipt(i).unwrap().person == other)));
    a.desk.update(cx, |d, _| {
        let mut s = (*d.state).clone();
        s.all = false;
        (d.state, d.posed) = (Arc::new(s), true);
    });
    a.desk.update(cx, |d, cx| d.arrange(cx));
    assert_eq!(a.read(cx, |d| d.list.place.clone()), Place::All);
}

#[gpui_kit::test]
async fn the_columns_sort_the_list(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    let amounts = |cx: &mut TestAppContext| {
        a.desk.update(cx, |d, cx| d.sort_by(Column::Amount, cx));
        a.read(cx, |d| d.listed().iter().map(|i| d.state.receipt(i).unwrap().euro()).collect::<Vec<_>>())
    };
    let (down, up) = (amounts(cx), amounts(cx));
    assert!(down.is_sorted_by(|a, b| a >= b) && up.is_sorted() && down.len() == up.len());
    a.desk.update(cx, |d, cx| d.sort_by(Column::Category, cx));
    // what has no category yet comes last
    assert!(a.read(cx, |d| d.state.receipt(d.listed().last().unwrap()).unwrap().fields.category.is_empty()));
}

#[gpui_kit::test]
async fn a_new_receipt_begins_with_a_question(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    a.keys(cx, &[&main("n")]);
    assert!(a.read(cx, |d| d.is_adding()));
    a.keys(cx, &["escape"]);
    assert!(a.read(cx, |d| !d.is_adding() && d.open.is_none()));
}

#[gpui_kit::test]
async fn the_bar_stands_on_the_left_where_there_is_room(cx: &mut TestAppContext) {
    let measure = |a: &App1, cx: &mut TestAppContext| cx.update_window(a.window, |_, w, cx| {
        let d = a.desk.read(cx);
        (d.side(w), d.is_narrow(w), d.width(w) - d.sheet_width(w))
    }).unwrap();
    // beside the open receipt something of the list stays visible
    let wide = open(cx, true).await;
    wide.show(cx, "Frühstück");
    let (side, narrow, rest) = measure(&wide, cx);
    assert!(side == crate::theme::SIDE && !narrow && rest > 200.);
    let laptop = open_sized(cx, true, true, 1280.).await;
    laptop.show(cx, "Frühstück");
    assert!(measure(&laptop, cx).2 > 150.);
    // less room: the receipt has all of it, the bar keeps its place
    let middle = open_sized(cx, true, true, 1000.).await;
    middle.show(cx, "Frühstück");
    let (side, narrow, rest) = measure(&middle, cx);
    assert!(side == crate::theme::SIDE && !narrow && rest < 10.);
    // less still: the pages go into a menu, two things stay side by side
    let small = open_sized(cx, true, true, 800.).await;
    let (side, narrow, _) = measure(&small, cx);
    assert!(side == 0. && !narrow);
    // a narrow window shows one thing at a time, and every page is still reached
    let narrow = open_sized(cx, true, true, 700.).await;
    let (side, one, _) = measure(&narrow, cx);
    assert!(side == 0. && one);
    cx.update_window(narrow.window, |_, w, cx| narrow.desk.update(cx, |d, cx| d.go(desk::Page::Lists, w, cx))).unwrap();
    narrow.keys(cx, &[]);
    assert_eq!(narrow.read(cx, |d| d.page), desk::Page::Lists);
}

#[gpui_kit::test]
async fn pages_for_admins_are_only_for_them(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| { d.go(desk::Page::People, w, cx); d.refresh(w, cx) })).unwrap();
    assert_eq!(a.read(cx, |d| d.page), desk::Page::Receipts);
    let b = open(cx, true).await;
    assert_eq!(b.read(cx, |d| d.waiting()), 1);
    cx.update_window(b.window, |_, w, cx| b.desk.update(cx, |d, cx| d.open_settings(Default::default(), w, cx))).unwrap();
    b.keys(cx, &["escape"]);
    assert_eq!(b.read(cx, |d| d.page), desk::Page::Receipts);
}

#[gpui_kit::test]
async fn a_rate_stays_open_until_the_server_has_it(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    let day = chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| {
        d.go(desk::Page::Rates, w, cx);
        d.open_rate(crate::rates::Open::Known("FR".into(), day), w, cx);
    })).unwrap();
    let sum = |a: &App1, text: &str, cx: &mut TestAppContext| {
        cx.update_window(a.window, |_, w, cx| {
            let i = a.desk.read(cx).rates.inputs().1[0].clone();
            i.update(cx, |i, cx| i.set_value(text.to_string(), w, cx));
        }).unwrap();
        a.keys(cx, &["enter"]);
        a.read(cx, |d| d.rates.inputs().2.clone().unwrap_or_default())
    };
    assert_eq!(sum(&a, "viel", cx), "24 Stunden: Das ist kein Betrag.");
    // the preview has no server: it says so, and what was typed is still there
    assert_eq!(sum(&a, "61,50", cx), "In der Vorschau gibt es keinen Server.");
    assert!(a.read(cx, |d| d.rates.is_open()));
    a.keys(cx, &["escape"]);
    assert!(a.read(cx, |d| !d.rates.is_open() && d.page == desk::Page::Rates));
}

#[gpui_kit::test]
async fn what_may_not_be_deleted_stays(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    let (may, not): (Vec<_>, Vec<_>) = a.read(cx, |d| d.listed().into_iter().partition(|id| d.state.may_delete(d.state.receipt(id).unwrap())));
    let asked = a.read(cx, |d| d.state.receipts.iter().find(|r| r.status == Status::Question).unwrap().id.clone());
    assert!(!may.is_empty() && not.contains(&asked));
    let remove = |cx: &mut TestAppContext, ids: Vec<String>| {
        cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.remove(ids, w, cx))).unwrap();
        a.read(cx, |d| d.listed())
    };
    assert!(remove(cx, vec![asked.clone()]).contains(&asked));
    // of several those go that may
    let all = [may, not.clone()].concat();
    assert_eq!(remove(cx, all).into_iter().collect::<std::collections::BTreeSet<_>>(), not.into_iter().collect());
}

#[gpui_kit::test]
async fn admins_set_what_others_may_do(cx: &mut TestAppContext) {
    use groschen_client::link::proto::Admin;
    use groschen_model::{Deletable, Policy};
    let a = open(cx, true).await;
    let policy = Policy { delete: Deletable::Nothing, delete_all: true, free_after: Some(30) };
    let client = a.read(cx, |d| d.client.clone());
    client.admin(Admin::SetPolicy { policy }).await.unwrap();
    for part in [crate::settings::Part::Company, crate::settings::Part::Storage, crate::settings::Part::Access] {
        cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.open_settings(part, w, cx))).unwrap();
        a.keys(cx, &[]);
    }
    assert_eq!(a.read(cx, |d| d.state.policy), policy);
}

#[gpui_kit::test]
async fn the_settings_lead_back_to_where_one_was(cx: &mut TestAppContext) {
    use crate::settings::Part;
    let a = open(cx, true).await;
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.go(Page::Trips, w, cx))).unwrap();
    // every part is drawn, beside the bar and folded
    for part in Part::groups(true).into_iter().flat_map(|g| g.1) {
        cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| {
            d.prefs.folded ^= true;
            d.open_settings(part, w, cx)
        }))
        .unwrap();
        a.keys(cx, &[]);
        assert_eq!(a.read(cx, |d| (d.page, d.settings.open, d.settings.part)), (Page::Trips, true, part));
    }
    a.keys(cx, &["escape"]);
    assert_eq!(a.read(cx, |d| (d.page, d.settings.open)), (Page::Trips, false));
}

#[gpui_kit::test]
async fn the_search_of_the_settings_leads_there(cx: &mut TestAppContext) {
    use crate::settings::Part;
    for admin in [true, false] {
        let a = open(cx, admin).await;
        cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.open_settings(Part::General, w, cx))).unwrap();
        a.keys(cx, &[]);
        assert_eq!(a.desk.update(cx, |d, cx| d.lost_hits(cx)), Vec::<&str>::new());
    }
    let a = open(cx, true).await;
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| {
        d.open_settings(Part::General, w, cx);
        d.find_setting(w, cx);
    })).unwrap();
    a.keys(cx, &["=mikrofon", "enter"]);
    assert_eq!(a.read(cx, |d| (d.settings.open, d.settings.part)), (true, Part::Ai));
    // first out of the search, then out of the settings
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.find_setting(w, cx))).unwrap();
    a.keys(cx, &["=x", "escape"]);
    assert!(a.read(cx, |d| d.settings.open));
    a.keys(cx, &["escape"]);
    assert!(a.read(cx, |d| !d.settings.open));
}

#[gpui_kit::test]
async fn keys_do_not_reach_the_receipt_behind_the_settings(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    a.show(cx, "Mittagessen");
    let id = a.open_id(cx);
    let before = a.read(cx, |d| d.state.receipt(&id).unwrap().status);
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.open_settings(Default::default(), w, cx))).unwrap();
    a.keys(cx, &[&main("enter"), "delete"]);
    assert_eq!(a.read(cx, |d| d.state.receipt(&id).map(|r| (r.status, r.deleted))), Some((before, None)));
}

#[gpui_kit::test]
async fn a_checked_receipt_stays_open_if_one_wants_that(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    a.desk.update(cx, |d, _| d.prefs.go_on = false);
    a.show(cx, "Mittagessen");
    let id = a.open_id(cx);
    a.keys(cx, &[&main("enter")]);
    assert_eq!((a.read(cx, |d| d.state.receipt(&id).unwrap().status), a.open_id(cx)), (Status::Checked, id));
}

#[gpui_kit::test]
async fn a_question_before_removing_is_answered_with_keys(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    let ask = |a: &App1, cx: &mut TestAppContext| cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.confirm("Weg?", "", "Weg", |d, _, _| d.list.filter_open = true, w, cx))).unwrap();
    ask(&a, cx);
    a.keys(cx, &["escape"]);
    assert!(a.read(cx, |d| d.dialog.is_none() && !d.list.filter_open));
    ask(&a, cx);
    a.keys(cx, &["enter"]);
    assert!(a.read(cx, |d| d.dialog.is_none() && d.list.filter_open));
}

#[gpui_kit::test]
async fn leaving_a_field_takes_its_value(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    cx.update_window(a.window, |_, w, _| w.activate_window()).unwrap();
    a.show(cx, "Frühstück");
    let id = a.open_id(cx);
    a.keys(cx, &["enter", &main("a"), "=8,1", "tab"]);
    assert_eq!(a.read(cx, |d| d.state.receipt(&id).unwrap().fields.gross), Some(810));
}

#[gpui_kit::test]
async fn a_trip_is_entered_with_keys(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    cx.update_window(a.window, |_, w, cx| {
        w.activate_window();
        a.desk.update(cx, |d, cx| d.go(desk::Page::Trips, w, cx))
    })
    .unwrap();
    a.keys(cx, &[]);
    let n = a.read(cx, |d| d.state.trips.len());
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.new_trip(w, cx))).unwrap();
    a.keys(cx, &["=Schulung", "tab"]);
    let (now, title) = a.read(cx, |d| (d.state.trips.len(), d.state.trips.iter().any(|t| t.title == "Schulung")));
    assert!(now == n + 1 && title);
}

#[gpui_kit::test]
async fn what_is_typed_becomes_a_receipt(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    let n = a.read(cx, |d| d.state.receipts.len());
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.compose(crate::compose::Purpose::New, false, w, cx))).unwrap();
    // nothing to send yet
    a.keys(cx, &[&main("enter")]);
    assert!(a.read(cx, |d| d.compose.is_some()));
    a.keys(cx, &["=Parken 4 Euro", &main("enter")]);
    assert!(a.read(cx, |d| d.compose.is_none() && d.state.receipts.len() == n + 1 && d.open_receipt().unwrap().spoken == "Parken 4 Euro"));
}

#[gpui_kit::test]
async fn another_code_does_not_silently_delete_what_was_not_sent(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    let blocked = State { standing: Standing::Blocked, unsent: ["x".to_string()].into(), ..Default::default() };
    a.desk.update(cx, |d, _| (d.state, d.posed) = (Arc::new(blocked), true));
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.other_code(w, cx))).unwrap();
    assert!(a.read(cx, |d| d.dialog.is_some()));
    a.keys(cx, &["escape"]);
    assert!(a.read(cx, |d| d.dialog.is_none() && d.state.unsent.len() == 1));
}

/// A server without an AI: one types what the picture beside it says, receipt after receipt.
#[gpui_kit::test]
async fn without_an_ai_receipts_are_filled_in_one_after_the_other(cx: &mut TestAppContext) {
    let a = open_with(cx, false, false).await;
    cx.update_window(a.window, |_, w, _| w.activate_window()).unwrap();
    let old = a.read(cx, |d| d.state.receipts.iter().find(|r| r.is_to_fill()).unwrap().id.clone());
    assert!(a.read(cx, |d| d.state.receipts.iter().all(|r| r.status != Status::Reading)), "nobody is coming");
    let new = a.read(cx, |d| d.client.add(vec![groschen_client::NewFile { name: "taxi.jpg".into(), data: groschen_samples::TAXI.picture.to_vec(), ..Default::default() }], "", vec![]).unwrap());
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| {
        d.show_new(new.clone(), w, cx);
        d.start_filling(w, cx);
    }))
    .unwrap();
    assert_eq!(a.read(cx, |d| d.next_to_fill()), Some(old));
    a.keys(cx, &["=23,50", "tab", "tab", "=Taxi", "tab"]);
    cx.update_window(a.window, |_, _, cx| a.desk.update(cx, |d, cx| d.change(Change::Date(chrono::NaiveDate::from_ymd_opt(2027, 1, 14)), cx))).unwrap();
    let r = a.read(cx, |d| d.client.state().receipt(&new).unwrap().clone());
    assert_eq!((r.fields.gross, r.fields.what.as_str(), r.files.len(), r.is_to_fill()), (Some(2350), "Taxi", 1, false));
}

/// The result of reading arrives while somebody is at it.
#[gpui_kit::test]
async fn what_is_typed_while_a_receipt_is_read_stays(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    cx.update_window(a.window, |_, w, _| w.activate_window()).unwrap();
    let id = a.read(cx, |d| d.state.receipts.iter().find(|r| r.status == Status::Reading).unwrap().id.clone());
    cx.update_window(a.window, |_, w, cx| {
        a.desk.update(cx, |d, cx| {
            d.open(Some(id.clone()), w, cx);
            w.focus(&d.list_focus, cx);
        })
    })
    .unwrap();
    // the amount is taken over, past the currency the description is still being typed
    a.keys(cx, &["enter", "=4,2", "tab", "tab", "=Kaff"]);
    let read = |v: Change| (v, Mark { source: Source::Ai, ..Default::default() });
    let found = Found { values: vec![read(Change::Gross(Some(999))), read(Change::What("Tee".into())), read(Change::Merchant("Backstube".into()))], ..Default::default() };
    cx.update_window(a.window, |_, w, cx| {
        a.desk.update(cx, |d, cx| {
            let mut s = (*d.state).clone();
            let r = s.receipts.iter_mut().find(|r| r.id == id).unwrap();
            *r = take(r, &found, 9, &s.lists).0;
            (d.state, d.posed) = (Arc::new(s), true);
            d.fill_form(w, cx);
        })
    })
    .unwrap();
    let text = |cx: &mut TestAppContext, f: Field| cx.update(|cx| a.desk.read(cx).form.inputs[&f].read(cx).value().to_string());
    assert_eq!([Field::Gross, Field::What, Field::Merchant].map(|f| text(cx, f)), ["4,20", "Kaff", "Backstube"]);
    a.keys(cx, &["=ee", "tab"]);
    let r = a.read(cx, |d| d.client.state().receipt(&id).unwrap().clone());
    assert_eq!((r.fields.gross, r.fields.what.as_str(), r.marks[&Field::What].source), (Some(420), "Kaffee", Source::Person));
}

#[gpui_kit::test]
async fn paying_somebody_can_be_taken_back(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.go(desk::Page::Payouts, w, cx))).unwrap();
    a.keys(cx, &[]);
    let (due, paid) = a.read(cx, |d| (d.dues(), d.paid().len()));
    let first = due[0].payout.clone();
    assert!(due.len() > 1 && a.read(cx, |d| d.payouts.open == Some(Chosen::Due(first.person.clone()))));
    let ids: Vec<String> = first.receipts.iter().chain(&first.trips).map(|(i, _)| i.clone()).collect();
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.pay_these(&ids, w, cx))).unwrap();
    a.keys(cx, &[]);
    // the next one is open, and the payout says what was in it
    let (left, now) = a.read(cx, |d| (d.dues(), d.paid()));
    assert_eq!((left.len(), now.len()), (due.len() - 1, paid + 1));
    assert!(now.iter().any(|p| (&p.person, p.total(), p.count()) == (&first.person, first.total(), first.count())));
    assert!(a.read(cx, |d| d.payouts.open == Some(Chosen::Due(left[0].payout.person.clone()))));
    a.keys(cx, &[&main("z")]);
    assert_eq!(a.read(cx, |d| (d.dues(), d.paid().len())), (due, paid));
    // what was paid a while ago is asked about first
    let old = a.read(cx, |d| d.paid()[0].clone());
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.unpay(old.id.clone(), w, cx))).unwrap();
    assert_eq!(a.read(cx, |d| d.paid().len()), paid);
    a.keys(cx, &["enter"]);
    assert_eq!(a.read(cx, |d| d.paid().len()), paid - 1);
}

#[gpui_kit::test]
async fn rejecting_asks_for_the_reason(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    a.show(cx, "Frühstück");
    let id = a.open_id(cx);
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.compose(crate::compose::Purpose::Reject(vec![id.clone()]), false, w, cx))).unwrap();
    a.keys(cx, &[&main("enter")]);
    assert!(a.read(cx, |d| d.compose.is_some()), "not without one");
    a.keys(cx, &["=Privat", &main("enter")]);
    let r = a.read(cx, |d| d.state.receipt(&id).unwrap().clone());
    assert!(a.read(cx, |d| d.compose.is_none() && !d.may_edit(&r)));
    assert_eq!((r.status, r.reason.as_str()), (Status::Rejected, "Privat"));
}

#[gpui_kit::test]
async fn somebody_is_invited_by_name(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let a = open(cx, true).await;
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.open_invite(w, cx))).unwrap();
    a.keys(cx, &["enter"]);
    assert!(a.read(cx, |d| d.dialog.as_ref().is_some_and(|d| !d.is_code())), "nobody without a name");
    a.keys(cx, &["=Dora Neu", "enter"]);
    assert!(a.read(cx, |d| d.dialog.as_ref().is_some_and(|d| d.is_code())));
}

#[gpui_kit::test]
async fn receipts_are_checked_one_after_the_other_with_single_keys(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    let queue = a.read(cx, |d| d.to_review());
    assert!(queue.len() > 2);
    cx.update_window(a.window, |_, w, cx| a.desk.update(cx, |d, cx| d.start_review(w, cx))).unwrap();
    a.keys(cx, &[]);
    assert_eq!(a.open_id(cx), queue[0]);
    // skipping leaves it as it is
    a.keys(cx, &["right"]);
    assert_eq!(a.open_id(cx), queue[1]);
    a.keys(cx, &["enter"]);
    assert_eq!(a.open_id(cx), queue[2]);
    let status = |cx: &mut TestAppContext, i: usize| a.read(cx, |d| d.state.receipt(&queue[i]).unwrap().status);
    assert_eq!((status(cx, 0), status(cx, 1)), (Status::Open, Status::Checked));
    // a question is written first; its letters check nothing
    a.keys(cx, &["r"]);
    assert!(a.read(cx, |d| d.compose.is_some()));
    a.keys(cx, &["=r", "escape"]);
    assert_eq!((a.open_id(cx), status(cx, 2)), (queue[2].clone(), Status::Open));
    // turned down with the reason, and on to the next
    a.keys(cx, &["a", "=Privat", &main("enter")]);
    assert_eq!(status(cx, 2), Status::Rejected);
    for _ in 3..queue.len() {
        a.keys(cx, &["enter"]);
    }
    assert!(a.read(cx, |d| d.page == Page::Review && d.open.is_none() && d.to_review() == queue[..1]));
    a.keys(cx, &["escape"]);
    assert!(a.read(cx, |d| d.page == Page::Home));
}

#[gpui_kit::test]
async fn the_command_menu_leads_anywhere(cx: &mut TestAppContext) {
    let a = open(cx, false).await;
    a.keys(cx, &[&main("k"), "=reisen", "enter"]);
    assert!(a.read(cx, |d| d.palette.is_none() && d.page == Page::Trips));
    a.keys(cx, &[&main("k"), "=taxi", "enter"]);
    assert!(a.read(cx, |d| d.page == Page::Receipts && d.open_receipt().unwrap().title().starts_with("Taxi")));
    // Esc closes the menu and nothing else
    a.keys(cx, &[&main("k"), "escape"]);
    assert!(a.read(cx, |d| d.palette.is_none() && d.open.is_some()));
}

impl App1 {
    fn on<T>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Desk, &mut gpui_kit::Window, &mut gpui_kit::Context<Desk>) -> T) -> T {
        let out = cx.update_window(self.window, |_, w, cx| self.desk.update(cx, |d, cx| f(d, w, cx))).unwrap();
        self.keys(cx, &[]);
        out
    }

    /// Until the answer is there. It comes from another thread.
    async fn answered(&self, cx: &mut TestAppContext) {
        for _ in 0..500 {
            self.keys(cx, &[]);
            if !self.read(cx, |d| d.ask.is_waiting()) {
                return;
            }
            cx.background_executor.timer(std::time::Duration::from_millis(10)).await;
        }
        panic!("no answer");
    }
}

#[gpui_kit::test]
async fn a_question_is_typed_and_answered(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let a = open(cx, true).await;
    a.on(cx, |d, w, cx| d.go(Page::Ask, w, cx));
    // the field has the keyboard; Shift+Enter is a new line
    a.keys(cx, &["=Was ist", "shift-enter", "=offen?"]);
    assert_eq!(a.read(cx, |d| d.chats().len()), 0);
    a.keys(cx, &["enter"]);
    a.answered(cx).await;
    let chats = a.read(cx, |d| d.chats());
    assert_eq!((chats.len(), chats[0].turns.len(), chats[0].all), (1, 1, true));
    assert_eq!(chats[0].turns[0].question, "Was ist\noffen?");
    assert!(chats[0].turns[0].told.is_some(), "{}", chats[0].turns[0].problem);
    // the next one belongs to the same chat, nothing typed asks nothing
    a.keys(cx, &["enter", "=Und sonst?", "enter"]);
    a.answered(cx).await;
    let chats = a.read(cx, |d| d.chats());
    assert_eq!((chats.len(), chats[0].turns.len()), (1, 2));
    // it is there again after another page, and a new one starts empty
    a.on(cx, |d, w, cx| d.go(Page::Home, w, cx));
    a.on(cx, |d, w, cx| d.go(Page::Ask, w, cx));
    assert_eq!(a.read(cx, |d| d.ask.open.clone()), Some(chats[0].id.clone()));
    a.on(cx, |d, w, cx| d.show_chat(None, w, cx));
    a.keys(cx, &["=Neu", "enter"]);
    a.answered(cx).await;
    assert_eq!(a.read(cx, |d| d.chats().len()), 2);
}

#[gpui_kit::test]
async fn without_ai_nobody_is_asked(cx: &mut TestAppContext) {
    let a = open_with(cx, true, false).await;
    assert!(!a.read(cx, |d| d.pages()).contains(&Page::Ask));
}

#[gpui_kit::test]
async fn the_month_shows_what_is_missing(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    a.on(cx, |d, w, cx| d.go(Page::MonthEnd, w, cx));
    let month = a.read(cx, |d| d.month_to_close());
    let gaps = a.read(cx, |d| d.gaps(month));
    assert!(!gaps.is_empty());
    // a click on the first one shows exactly these receipts
    a.on(cx, |d, w, cx| d.fill_gap(gaps[0].to.clone(), w, cx));
    let (page, listed) = a.read(cx, |d| (d.page, d.listed()));
    assert_eq!(page, Page::Receipts);
    let crate::month_end::To::Receipts(_, mut ids) = gaps[0].to.clone() else { panic!("{:?}", gaps[0]) };
    let mut listed = listed;
    ids.sort();
    listed.sort();
    assert_eq!(listed, ids);
    // a month without anything has nothing missing and can still be looked at
    a.on(cx, |d, w, cx| {
        d.go(Page::MonthEnd, w, cx);
        d.show_month(chrono::NaiveDate::from_ymd_opt(2001, 1, 1).unwrap(), cx);
    });
    assert_eq!(a.read(cx, |d| d.gaps(d.month_to_close()).len()), 0);
}

#[gpui_kit::test]
async fn an_admin_enters_a_receipt_for_somebody_else(cx: &mut TestAppContext) {
    let a = open(cx, true).await;
    let other = a.read(cx, |d| d.state.people.iter().find(|p| p.id != d.state.me.id && p.access == groschen_model::Access::Active).unwrap().id.clone());
    a.on(cx, |d, w, cx| d.open_add_for(Some(other.clone()), w, cx));
    a.on(cx, |d, w, cx| {
        d.go_on_adding(w, cx);
        d.add_by_hand(w, cx);
    });
    let id = a.open_id(cx);
    assert_eq!(a.read(cx, |d| d.state.receipt(&id).unwrap().person.clone()), other);
    // the next one is one's own again, also after the dialog was only closed
    a.on(cx, |d, w, cx| d.open_add_for(Some(other.clone()), w, cx));
    a.keys(cx, &["escape"]);
    assert_eq!(a.read(cx, |d| (d.dialog.is_some(), d.adding_for.clone())), (false, None));
    a.on(cx, |d, w, cx| d.add_by_hand(w, cx));
    let id = a.open_id(cx);
    assert!(a.read(cx, |d| d.state.receipt(&id).unwrap().person == d.state.me.id));
}

#[gpui_kit::test]
async fn a_month_is_written_twice_without_replacing_anything(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let a = open(cx, true).await;
    let dir = a.dir.join("monat");
    std::fs::create_dir_all(&dir).unwrap();
    for files in [2, 4] {
        a.on(cx, |d, w, cx| d.write_month(d.month_to_close(), dir.clone(), w, cx));
        for _ in 0..1000 {
            a.keys(cx, &[]);
            if a.read(cx, |d| d.is_written()) {
                break;
            }
            cx.background_executor.timer(std::time::Duration::from_millis(10)).await;
        }
        assert!(a.read(cx, |d| d.is_written()));
        a.keys(cx, &["escape"]);
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap()).map(|f| (f.file_name().into_string().unwrap(), f.metadata().unwrap().len())).collect();
        assert_eq!(names.len(), files, "{names:?}");
        assert!(names.iter().all(|(n, len)| *len > 1000 && (n.ends_with(".pdf") || n.ends_with(".xlsx"))), "{names:?}");
    }
}
