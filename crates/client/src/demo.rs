//! Made-up people and receipts, for the preview without a server and for screenshots.

use crate::{Client, Inner, State, apply, lock, shown_all};
use chrono::NaiveDate;
use groschen_link::proto::{Account, AiState, Chosen, Device, DeviceKind, LogEntry, Me, PersonDevices, Stored, Told};
use groschen_link::{Address, Reach, Ticket, net};
use groschen_model::format::money;
use groschen_model::receipt::{Hint, HintKind, Reading};
use groschen_model::{Access, CostCenter, Day, Field, FileRef, Item, Lists, LogLine, Mark, Op, Paid, Payment, Person, Policy, Receipt, Source, Status, Trip, file_id};
use groschen_samples as samples;

const ANNA: &str = "0000000000000000000000ANNA";
const BEN: &str = "00000000000000000000000BEN";
const CEM: &str = "00000000000000000000000CEM";
const PAYOUT: &str = "0000000000000000000000PAY0";
/// The device that waits to be let in.
pub const WAITING: &str = "a";
const TRIP: &str = "000000000000000000000TR1P0";

fn server() -> Address {
    Address { id: net::device_id(&[7; 32]), reach: Reach::Public, relay: None, addrs: vec![] }
}

pub fn ticket(company: bool) -> String {
    Ticket { server: server(), code: "MVSTERMVSTER".into(), company }.to_text()
}

fn at(day: u32, hour: u32) -> i64 {
    NaiveDate::from_ymd_opt(2027, 1, day).and_then(|d| d.and_hms_opt(hour, 12, 0)).map_or(0, |t| t.and_utc().timestamp())
}

fn person(id: &str, name: &str, admin: bool, cost_center: &str) -> Person {
    Person { id: id.into(), name: name.into(), access: Access::Active, admin, cost_center: cost_center.into(), created: at(4, 9), rev: 1 }
}

pub fn inner(admin: bool, ai: bool) -> Inner {
    let lists = Lists {
        cost_centers: [("k1", "1000", "Vertrieb"), ("k2", "2000", "Entwicklung")].map(|(id, number, name)| CostCenter { id: id.into(), number: number.into(), name: name.into(), retired: false }).into(),
        projects: ["Messe Musterstadt", "Nordwerk"].map(|n| Item { id: n.into(), name: n.into(), ..Default::default() }).into(),
        ..Lists::preset()
    };
    let anna = person(ANNA, "Anna Beispiel", admin, "k1");
    let mut i = Inner {
        server: Some(server()),
        me: Me { person: Some(anna.clone()), company: "Musterfirma".into(), ai, dictation: ai, policy: Policy::default(), version: env!("CARGO_PKG_VERSION").into() },
        online: true,
        lists,
        rates: groschen_model::rates::preset(),
        ..Default::default()
    };
    i.people.insert(ANNA.into(), anna);
    if admin {
        i.all = true;
        i.people.insert(BEN.into(), person(BEN, "Ben Muster", false, "k2"));
        i.people.insert(CEM.into(), person(CEM, "Cem Probe", false, "k1"));
    }
    let trip = Trip {
        id: TRIP.into(),
        person: ANNA.into(),
        title: "Messe Musterstadt".into(),
        place: "Musterstadt".into(),
        start: NaiveDate::from_ymd_opt(2027, 1, 13).and_then(|d| d.and_hms_opt(7, 30, 0)).unwrap_or_default(),
        end: NaiveDate::from_ymd_opt(2027, 1, 15).and_then(|d| d.and_hms_opt(20, 15, 0)).unwrap_or_default(),
        project: "Messe Musterstadt".into(),
        cost_center: "k1".into(),
        days: [14, 15].map(|d| Day { date: NaiveDate::from_ymd_opt(2027, 1, d).unwrap_or_default(), breakfast: true, ..Default::default() }).into(),
        status: Status::Open,
        created: at(12, 10),
        ..Default::default()
    };
    i.trips.insert(TRIP.into(), trip);
    if admin {
        let trip = Trip {
            id: "000000000000000000000TR1P1".into(),
            person: BEN.into(),
            title: "Kundenbesuch".into(),
            place: "Musterdorf".into(),
            rate: "CH".into(),
            start: NaiveDate::from_ymd_opt(2027, 1, 19).and_then(|d| d.and_hms_opt(6, 40, 0)).unwrap_or_default(),
            end: NaiveDate::from_ymd_opt(2027, 1, 20).and_then(|d| d.and_hms_opt(19, 0, 0)).unwrap_or_default(),
            cost_center: "k2".into(),
            status: Status::Checked,
            created: at(20, 10),
            ..Default::default()
        };
        i.trips.insert(trip.id.clone(), trip);
    }
    for (n, (s, who, status, category, on_trip, occasion)) in [
        (&samples::TAXI, ANNA, Status::Checked, "fahrt", false, "Kundentermin"),
        (&samples::MEAL, ANNA, Status::Question, "bewirtung", true, "Abendessen nach der Messe"),
        (&samples::BAKERY, ANNA, Status::Open, "verpflegung", true, ""),
        (&samples::FUEL, ANNA, Status::Open, "tanken", false, "Fahrt zum Kunden"),
        (&samples::HOTEL, ANNA, Status::Open, "uebernachtung", true, "Messe"),
        (&samples::TRAIN, ANNA, Status::Checked, "fahrt", true, "Messe"),
        (&samples::OFFICE, ANNA, Status::Refunded, "buero", false, ""),
        (&samples::SWISS, BEN, Status::Open, "verpflegung", false, "Kundenbesuch"),
        (&samples::PARKING, CEM, Status::Checked, "parken", false, "Messebesuch"),
    ]
    .into_iter()
    .enumerate()
    {
        if who != ANNA && !admin {
            continue;
        }
        let mut f = samples::truth(s.name);
        (f.category, f.occasion, f.cost_center) = (category.into(), occasion.into(), "k1".into());
        if on_trip {
            (f.trip, f.project) = (TRIP.into(), "Messe Musterstadt".into());
        }
        if f.currency == "CHF" {
            f.euro = Some(3724);
        }
        let mut r = Receipt { id: format!("{n:026}"), person: who.into(), created: at(f.date.map_or(1, |d| chrono::Datelike::day(&d)), 8 + n as u32), status, files: vec![file(s)], fields: f, reading: Reading { tries: 1, model: "vorschau".into(), done: Some(at(20, 9)), ..Default::default() }, rev: n as u64 + 1, ..Default::default() };
        for field in Field::ALL {
            if !r.get(field).is_empty() {
                r.marks.insert(field, Mark { source: Source::Ai, doubt: String::new() });
            }
        }
        if status == Status::Refunded {
            r.paid = Some(Paid { payout: PAYOUT.into(), at: at(18, 10), cents: r.euro().unwrap_or(0) });
        }
        match s.name {
            "restaurant" => {
                r.question = "Wer war beim Essen dabei?".into();
                r.hints = vec![Hint { kind: HintKind::Missing, text: "Für eine Bewirtung fehlen die Teilnehmer.".into() }, Hint { kind: HintKind::Confirmed, text: "Der Kassencode bestätigt den Betrag.".into() }];
            }
            "tankstelle" => {
                r.marks.insert(Field::Date, Mark { source: Source::Ai, doubt: "Schlecht lesbar".into() });
            }
            "baeckerei" => r.hints = vec![Hint { kind: HintKind::Confirmed, text: "Der Kassencode bestätigt den Betrag.".into() }],
            _ => {}
        }
        i.receipts.insert(r.id.clone(), r);
    }
    let waiting = Receipt { id: format!("{:026}", 99), person: ANNA.into(), created: at(20, 15), files: vec![FileRef { name: "Foto.jpg".into(), ..file(&samples::PARKING) }], ..Default::default() };
    i.receipts.insert(waiting.id.clone(), waiting);
    if let Some(r) = i.receipts.values_mut().find(|r| r.fields.payment == Payment::Unknown && r.status != Status::Reading) {
        r.marks.remove(&Field::Payment);
    }
    i
}

fn file(s: &samples::Sample) -> FileRef {
    FileRef { id: file_id(s.picture), name: format!("{}.jpg", s.name), kind: "image/jpeg".into(), size: s.picture.len() as u64, text: samples::text(s), codes: samples::till_code(s.name).map(Into::into).into_iter().collect(), ..Default::default() }
}

pub fn files(c: &Client) {
    let disk = lock(&c.disk);
    for s in samples::ALL {
        disk.put_file(&file_id(s.picture), s.picture).ok();
    }
}

/// There is nobody else to ask: what the rules make of it is the new state.
pub fn act(i: &mut Inner, op: &Op) {
    let mut s = shown_all(i);
    if apply(i, &mut s, op).is_ok() {
        (i.receipts, i.trips) = (s.receipts, s.trips);
    }
}

/// What would have been noted about a receipt or trip, as far as it can be told from what it says now.
pub fn log(s: &State, id: &str) -> Vec<LogEntry> {
    let line = |at, who: &str, what: &str, new: String| LogEntry { at, who: who.into(), line: LogLine { what: what.into(), old: String::new(), new } };
    if let Some(t) = s.trip(id) {
        return vec![line(t.created, s.person_name(&t.person), "Reise", "angelegt".into())];
    }
    let Some(r) = s.receipt(id) else { return vec![] };
    let mut l = vec![line(r.created, s.person_name(&r.person), "Beleg", "angelegt".into())];
    let who = |f| if r.marks.get(&f).is_some_and(|m| m.source == Source::Person) { s.person_name(&r.person) } else { "KI" };
    if !r.fields.merchant.is_empty() {
        l.push(line(r.created, who(Field::Merchant), "Händler", r.fields.merchant.clone()));
    }
    if let Some(g) = r.fields.gross {
        l.push(line(r.created, who(Field::Gross), "Betrag", money(g, &r.fields.currency)));
    }
    l
}

pub fn account(s: &State) -> Account {
    let of = |l: Vec<&Receipt>| Stored { receipts: l.len() as u64, files: l.iter().map(|r| r.files.len() as u64).sum(), bytes: l.iter().flat_map(|r| &r.files).map(|f| f.size).sum() };
    Account { recovery: None, own: of(s.receipts.iter().filter(|r| r.person == s.me.id).collect()), all: s.me.admin.then(|| of(s.receipts.iter().collect())) }
}

pub fn ai(s: &State) -> AiState {
    let admin = s.me.admin;
    let names = |l: &[&str]| if admin { l.iter().map(|m| m.to_string()).collect() } else { vec![] };
    AiState {
        there: true,
        on: s.ai,
        model: "beispiel-modell".into(),
        models: names(&["beispiel-modell", "kleines-modell"]),
        problem: String::new(),
        chosen: admin.then(Chosen::default),
        speech_models: names(&["beispiel-sprache", "beispiel-sprache-schnell"]),
    }
}

pub fn devices() -> Vec<Device> {
    let d = |id: &str, name: &str, kind, this| Device { id: id.into(), name: name.into(), kind, added: at(4, 9), seen: at(20, 9), this };
    vec![d("a", "iPhone von Anna", DeviceKind::Phone, false), d("b", "BUERO-PC", DeviceKind::Computer, true)]
}

pub fn people(s: &State) -> Vec<PersonDevices> {
    let mut l: Vec<_> = s.people.iter().map(|p| PersonDevices { person: p.clone(), devices: if p.id == s.me.id { devices() } else { devices().into_iter().take(1).map(|d| Device { name: format!("iPhone von {}", p.name.split(' ').next().unwrap_or("")), this: false, ..d }).collect() }, invited: None }).collect();
    l.push(PersonDevices { person: Person { access: Access::Waiting, ..person("0000000000000000000000DANA", "Dana Neu", false, "") }, devices: devices().into_iter().take(1).map(|d| Device { name: "iPhone von Dana".into(), ..d }).collect(), invited: None });
    l.push(PersonDevices { person: person("0000000000000000000000EMMA", "Emma Muster", false, ""), devices: vec![], invited: Some(at(27, 9)) });
    l
}

#[cfg(test)]
mod tests {
    use crate::{Client, Config, NewFile, Observer, Secrets};
    use groschen_link::proto::{DeviceKind, NewDevice};
    use groschen_model::{Action, Change, Status};
    use std::sync::Arc;

    struct Nobody;
    impl Observer for Nobody {
        fn changed(&self) {}
    }
    impl Secrets for Nobody {
        fn read(&self, _: &str) -> Option<Vec<u8>> {
            None
        }
        fn write(&self, _: &str, _: Option<&[u8]>) -> bool {
            true
        }
    }

    #[test]
    fn the_preview_can_be_used() {
        let dir = std::env::temp_dir().join(format!("groschen-demo-{}", groschen_model::new_id()));
        let c = Client::demo(Config { dir: dir.clone(), device: NewDevice { name: "PC".into(), kind: DeviceKind::Computer }, secrets: Arc::new(Nobody), observer: Arc::new(Nobody) }, true, true).unwrap();
        let s = c.state();
        assert!(s.receipts.len() == 10 && s.people.len() == 3 && s.all);
        for p in &s.people {
            assert!(groschen_model::id::is_id(&p.id), "{}", p.id);
        }
        for r in &s.receipts {
            assert!(groschen_model::id::is_id(&r.id) && c.file_here(r.files[0].pictures()[0]).is_some());
        }
        assert!(groschen_model::id::is_id(&s.trips[0].id));
        let id = c.add(vec![NewFile { name: "a.pdf".into(), data: b"%PDF-1.7".to_vec(), ..Default::default() }], "", vec![]).unwrap();
        c.act(Action::Edit { receipt: id.clone(), changes: vec![Change::Gross(Some(500))] }).unwrap();
        c.act(Action::SetStatus { receipt: id.clone(), status: Status::Checked, text: String::new() }).unwrap();
        let s = c.state();
        let r = s.receipt(&id).unwrap();
        assert_eq!((r.fields.gross, r.status, r.files[0].kind.as_str()), (Some(500), Status::Checked, "application/pdf"));
        assert!(c.act(Action::Delete { receipt: id }).is_err());
        assert!(Client::look_at_code(&super::ticket(true)).unwrap().company);
        std::fs::remove_dir_all(dir).ok();
    }
}

/// What an AI might say: about receipts that are really there.
pub fn told(s: &State, all: bool) -> Told {
    let mut open: Vec<&Receipt> = s.receipts.iter().filter(|r| r.deleted.is_none() && (all || r.person == s.me.id) && matches!(r.status, Status::Open | Status::Question) && r.euro().is_some()).collect();
    open.sort_by_key(|r| std::cmp::Reverse(r.euro()));
    let sum = open.iter().filter_map(|r| r.euro()).sum();
    let lines: String = open.iter().take(3).map(|r| format!("- {}, **{}** [[{}]]\n", r.title(), money(r.euro().unwrap_or(0), "EUR"), r.id)).collect();
    Told { text: format!("Noch nicht geprüft sind **{} Belege** über zusammen **{}**. Die größten davon:\n\n{lines}", open.len(), money(sum, "EUR")), model: "beispiel-modell".into(), ..Default::default() }
}
