//! The preview through the same functions the app calls.

use groschen_mobile::{Core, DayDraft, Field, FieldText, NewFile, Observer, Query, Secrets, Status, TaxEntry};
use std::sync::Arc;

struct Nobody;
impl Observer for Nobody {
    fn changed(&self) {}
}
impl Secrets for Nobody {
    fn read(&self, _: String) -> Option<Vec<u8>> {
        None
    }
    fn write(&self, _: String, _: Option<Vec<u8>>) -> bool {
        true
    }
}

struct Folder(std::path::PathBuf);
impl Drop for Folder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn open() -> (Folder, Arc<Core>) {
    let dir = std::env::temp_dir().join(format!("groschen-mobile-{}", groschen_client::model::new_id()));
    let core = Core::demo(dir.join("demo").to_string_lossy().into(), true, Arc::new(Nobody), Arc::new(Nobody)).unwrap();
    (Folder(dir), core)
}

fn set(field: Field, text: &str) -> Vec<FieldText> {
    vec![FieldText { field, text: text.into() }]
}

#[test]
fn what_is_typed_becomes_a_value() {
    let (_dir, core) = open();
    let all = core.overview(Query::default());
    assert!(all.any && all.months.iter().map(|m| m.total.count).sum::<u32>() == all.total.count);
    let id = core.overview(Query { search: "super e10".into(), ..Default::default() }).months[0].rows[0].id.clone();

    core.edit(id.clone(), set(Field::Gross, "1.080,5")).unwrap();
    core.edit(id.clone(), set(Field::Date, "2027-01-16")).unwrap();
    assert!(core.edit(id.clone(), set(Field::Gross, "viel")).is_err());
    assert!(core.edit(id.clone(), set(Field::Date, "2027-02-30")).is_err());
    let r = core.receipt(&id).unwrap();
    let get = |f: Field| r.fields.iter().find(|x| x.field == f).unwrap();
    assert_eq!((r.amount.as_str(), get(Field::Gross).raw.as_str()), ("1.080,50\u{a0}€", "1.080,50"));
    assert_eq!((get(Field::Date).raw.as_str(), get(Field::Date).doubt.as_str()), ("2027-01-16", ""));

    // everything that can be shown can be put back in without changing it
    for f in r.fields.iter().filter(|f| !f.raw.is_empty()) {
        core.edit(id.clone(), set(f.field, &f.raw)).unwrap();
    }
    let again = core.receipt(&id).unwrap();
    assert_eq!(r.fields.iter().map(|f| &f.raw).collect::<Vec<_>>(), again.fields.iter().map(|f| &f.raw).collect::<Vec<_>>());

    core.edit_taxes(id.clone(), vec![TaxEntry { rate: 1900, net: "100".into(), tax: "19,00".into() }]).unwrap();
    assert_eq!(core.receipt(&id).unwrap().taxes[0].gross, "119,00");
}

#[test]
fn a_doubtful_value_can_be_confirmed() {
    let (_dir, core) = open();
    let q = Query { attention: true, search: "super e10".into(), ..Default::default() };
    let id = core.overview(q.clone()).months[0].rows[0].id.clone();
    core.confirm(id, Field::Date).unwrap();
    assert!(core.overview(q).months.is_empty());
}

#[test]
fn something_shared_arrives_once() {
    let (dir, core) = open();
    let path = dir.0.join("rechnung.pdf");
    std::fs::write(&path, b"%PDF-1.7 x").unwrap();
    let file = || vec![NewFile { name: "rechnung.pdf".into(), path: path.to_string_lossy().into(), ..Default::default() }];
    let id = core.new_id();
    assert!(!core.knows(&id));
    core.add(id.clone(), 1_800_000_000, file(), "Messe".into(), vec![]).unwrap();
    assert!(core.knows(&id) && core.add(id.clone(), 1_800_000_000, file(), String::new(), vec![]).is_err());
    core.delete(id.clone()).unwrap();
    assert!(core.receipt(&id).is_none() && core.knows(&id));
    core.restore(id.clone()).unwrap();
    assert_eq!(core.receipt(&id).unwrap().status, Status::Reading);

    std::fs::write(&path, b"MZ").unwrap();
    let odd = vec![NewFile { name: "setup.exe".into(), path: path.to_string_lossy().into(), ..Default::default() }];
    assert!(core.add(core.new_id(), 1_800_000_000, odd, String::new(), vec![]).is_err());
}

#[test]
fn trips_are_worth_what_the_tax_office_accepts() {
    let (_dir, core) = open();
    let row = core.trips().remove(0);
    assert_eq!(row.period, "13. bis 15. Januar");
    let t = core.trip(&row.id).unwrap();
    // 14 + (28 - 5.60) + (14 - 5.60): breakfast was part of the hotel
    assert_eq!((t.allowance.as_str(), t.days.len()), ("44,80\u{a0}€", 3));
    assert_eq!((t.days[1].reduction.as_str(), t.days[1].total.as_str()), ("−5,60\u{a0}€", "22,40\u{a0}€"));
    assert!(!t.receipts.is_empty());

    // tried out before it is stored
    let mut d = t.draft.clone();
    d.days.push(DayDraft { date: "2027-01-13".into(), breakfast: false, lunch: false, dinner: true, flat_night: false, rate: None });
    assert_eq!(core.look_at_trip(d.clone()).unwrap().allowance, "33,60\u{a0}€");
    assert_eq!(core.trip(&row.id).unwrap().allowance, t.allowance);
    core.put_trip(d.clone()).unwrap();
    assert_eq!(core.trip(&row.id).unwrap().allowance, "33,60\u{a0}€");

    // one day shorter: what was said about the last day goes with it
    d.end = "2027-01-14T20:00".into();
    assert_eq!(core.look_at_trip(d.clone()).unwrap().draft.days.len(), 2);
    d.end = "2027-01-12T20:00".into();
    assert!(core.look_at_trip(d.clone()).is_err() && core.put_trip(d).is_err());

    core.delete_trip(row.id.clone()).unwrap();
    assert!(core.trip(&row.id).is_none());
    core.put_trip(t.draft.clone()).unwrap();
    assert_eq!(core.trip(&row.id).unwrap().allowance, t.allowance);
}

#[test]
fn a_new_trip() {
    let (_dir, core) = open();
    let n = core.trips().len();
    let mut d = core.new_trip();
    assert_eq!(core.look_at_trip(d.clone()).unwrap().allowance, "14,00\u{a0}€");
    (d.title, d.rate) = ("Werksbesuch".into(), "FR".into());
    core.put_trip(d.clone()).unwrap();
    assert_eq!(core.trips().len(), n + 1);
    let t = core.trip(&d.id).unwrap();
    assert!(t.rate_name == "Frankreich" && t.days[0].place == "Frankreich" && !t.closed);
    assert!(core.places()[0].name == "Deutschland" && core.choices().trips.iter().any(|c| c.id == d.id));
}

#[test]
fn a_payout_is_news_and_says_what_it_was_for() {
    let (_dir, core) = open();
    let paid = core.overview(Query { status: Some(Status::Refunded), ..Default::default() }).months[0].rows[0].clone();
    let home = core.home();
    assert_eq!(home.check_number, "", "nobody waits here");
    let news = home.news.expect("everything is known");
    assert_eq!(news.len(), 1);
    assert_eq!((news[0].key.as_str(), news[0].text.as_str()), (format!("beleg/{}", paid.id).as_str(), paid.title.as_str()));
    assert_eq!((news[0].title.as_str(), news[0].short.as_str()), ("43,45\u{a0}€ ausgezahlt", "Ausgezahlt"));
    let r = core.receipt(&paid.id).unwrap();
    assert!(r.paid.starts_with("18. Januar") && r.reason.is_empty() && r.closed);
}
