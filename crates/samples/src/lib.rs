//! Made-up receipts with the values that are really on them. No shop, person or address in here exists.

use chrono::NaiveDate;
use groschen_model::{Fields, Payment, Tax};

pub struct Sample {
    /// Name of the file in `files/` without the ending.
    pub name: &'static str,
    /// The lines on it. `=` in front: large and centred, `-`: centred, `*`: bold, `#`: the QR code of the till.
    /// A tab moves the rest to the right edge.
    pub lines: &'static [&'static str],
    /// A4 instead of a till roll.
    pub sheet: bool,
    pub picture: &'static [u8],
}

macro_rules! sample {
    ($name:literal, $sheet:literal, $lines:expr) => {
        Sample { name: $name, lines: &$lines, sheet: $sheet, picture: include_bytes!(concat!("../files/", $name, ".jpg")) }
    };
}

pub static TAXI: Sample = sample!("taxi", false, [
    "=TAXI NORDSTERN", "-Wagen 214", "-Hafenallee 3, 20000 Musterhafen", "-Tel. 040 000000", "", "*QUITTUNG\tNr. 0087", "Datum\t12.01.2027", "Fahrt\tBahnhof - Messe", "", "*Betrag\t23,50 EUR",
    "enthält 7 % MwSt.\t1,54", "", "Bar bezahlt", "", "-Gute Fahrt!",
]);
pub static MEAL: Sample = sample!("restaurant", false, [
    "=Gasthaus Zur Linde", "-Lindenplatz 8", "-30000 Musterstadt", "-St.-Nr. 00/000/00000", "", "Tisch 12\tBon 4471", "13.01.2027\t20:47", "",
    "2 Tagesmenü 21,90\t43,80 B", "1 Saibling\t24,50 B", "1 Salat groß\t11,20 B", "3 Apfelschorle 4,20\t12,60 A", "2 Espresso 2,80\t5,60 A", "",
    "*SUMME\t97,70 EUR", "Trinkgeld\t7,30", "*Girocard\t105,00 EUR", "", "MwSt\tNetto  Steuer", "A 19 %\t15,29    2,91", "B  7 %\t74,30    5,20", "",
    "Angaben zum Nachweis der", "Höhe und der betrieblichen", "Veranlassung von Bewirtungen", "", "#", "-Vielen Dank für Ihren Besuch",
]);
pub static BAKERY: Sample = sample!("baeckerei", false, [
    "=Backstube Morgenrot", "-Marktgasse 2, 30000 Musterstadt", "", "14.01.2027 07:32\tBon 118", "", "2 Brezel 1,10\t2,20 B", "1 Käsebrötchen\t3,40 B", "1 Kaffee groß\t3,60 A", "",
    "*SUMME EUR\t9,20", "Bar\t10,00", "Rückgeld\t0,80", "", "A 19 %  3,03\t0,57", "B  7 %  5,23\t0,37", "", "#",
]);
pub static FUEL: Sample = sample!("tankstelle", false, [
    "=FREIE TANKSTELLE OST", "-Ringstraße 140", "-30000 Musterstadt", "", "*Beleg 20931", "15.01.2027\t18:05", "", "Säule 4  Super E10", "41,27 l x 1,739\t71,77 A", "Scheibenreiniger\t4,99 A", "",
    "*GESAMT EUR\t76,76", "", "19 % MwSt. A", "Netto\t64,50", "MwSt.\t12,26", "", "Kartenzahlung", "Firmenkarte ****0000",
]);
pub static HOTEL: Sample = sample!("hotel", true, [
    "=Hotel am Park", "-Parkweg 1, 30000 Musterstadt", "", "", "*Rechnung\tNr. 2027-00318", "Datum\t15.01.2027", "Gast\tAnna Beispiel", "Anreise\t13.01.2027", "Abreise\t15.01.2027", "", "",
    "*Leistung\tBetrag EUR", "", "2 Übernachtungen im Einzelzimmer, je 98,00\t196,00", "2 Frühstück, je 16,00\t32,00", "2 Tage Parken, je 12,00\t24,00", "", "*Gesamtbetrag\t252,00", "", "",
    "7 % MwSt. auf 228,00\tnetto 213,08   Steuer 14,92", "19 % MwSt. auf 24,00\tnetto  20,17   Steuer  3,83", "", "", "Bezahlt mit Kreditkarte. Vielen Dank für Ihren Aufenthalt.",
]);
pub static TRAIN: Sample = sample!("bahn", true, [
    "=Fahrkarte", "-Nordbahn Fernverkehr", "", "", "Auftrag\tX7K2P9", "Buchung\t08.01.2027", "", "*Musterhafen Hbf - Musterstadt Hbf", "Hinfahrt\t13.01.2027  08:14", "Rückfahrt\t15.01.2027  16:46", "1 Erwachsener, 2. Klasse", "", "",
    "*Gesamtpreis\t118,80 EUR", "enthaltene MwSt. 7 %\t7,77 EUR", "Netto\t111,03 EUR", "", "Zahlung per Kreditkarte",
]);
pub static OFFICE: Sample = sample!("buero", false, [
    "=Papier & Stift", "-Schulstraße 21", "-30000 Musterstadt", "", "05.01.2027 11:20\tBon 7702", "", "Druckerpapier 5x500\t27,49", "Textmarker 4er\t6,99", "Ordner breit 3x\t8,97", "", "*ZU ZAHLEN EUR\t43,45", "EC-Karte\t43,45", "",
    "19 % MwSt.\t6,94", "Nettobetrag\t36,51", "", "-Umtausch nur mit Beleg",
]);
pub static SWISS: Sample = sample!("schweiz", false, [
    "=Café Seeblick", "-Uferweg 5", "-8000 Musterdorf", "", "20.01.2027 12:55\tTisch 3", "", "1 Tagesteller\t24.50", "1 Mineral 0.5\t5.50", "1 Kaffee\t4.80", "", "*TOTAL CHF\t34.80", "", "inkl. 8.1% MWST\t2.61", "", "Kreditkarte\t34.80", "", "-Merci vilmal!",
]);
pub static PARKING: Sample = sample!("parken", false, [
    "=Parkhaus Messe", "-Messeallee 1", "", "Einfahrt\t12.01.2027 09:02", "Ausfahrt\t12.01.2027 17:48", "", "*Entgelt\t18,00 EUR", "inkl. 19 % MwSt.\t2,87 EUR", "", "Münzen\t18,00 EUR",
]);

pub static ALL: [&Sample; 9] = [&TAXI, &MEAL, &BAKERY, &FUEL, &HOTEL, &TRAIN, &OFFICE, &SWISS, &PARKING];

/// What a correct reading of it finds. Category, trip and the like are not on the paper.
pub fn truth(name: &str) -> Fields {
    let day = |d| NaiveDate::from_ymd_opt(2027, 1, d);
    let tax = |rate, net, tax| Tax { rate, net, tax };
    let f = |merchant: &str, what: &str, d, gross, taxes, payment| Fields { merchant: merchant.into(), what: what.into(), date: day(d), gross: Some(gross), taxes, payment, ..Default::default() };
    match name {
        "taxi" => Fields { number: "0087".into(), ..f("Taxi Nordstern", "Taxi Bahnhof – Messe", 12, 2350, vec![tax(700, 2196, 154)], Payment::Cash) },
        "restaurant" => Fields { number: "4471".into(), tip: Some(730), ..f("Gasthaus Zur Linde", "Abendessen", 13, 10500, vec![tax(1900, 1529, 291), tax(700, 7430, 520)], Payment::Private) },
        "baeckerei" => Fields { number: "118".into(), ..f("Backstube Morgenrot", "Frühstück", 14, 920, vec![tax(1900, 303, 57), tax(700, 523, 37)], Payment::Cash) },
        "tankstelle" => Fields { number: "20931".into(), ..f("Freie Tankstelle Ost", "Super E10 und Scheibenreiniger", 15, 7676, vec![tax(1900, 6450, 1226)], Payment::CompanyCard) },
        "hotel" => Fields { number: "2027-00318".into(), ..f("Hotel am Park", "2 Übernachtungen mit Frühstück und Parken", 15, 25200, vec![tax(700, 21308, 1492), tax(1900, 2017, 383)], Payment::Private) },
        "bahn" => Fields { number: "X7K2P9".into(), ..f("Nordbahn Fernverkehr", "Bahnfahrt Musterhafen – Musterstadt und zurück", 8, 11880, vec![tax(700, 11103, 777)], Payment::Private) },
        "buero" => Fields { number: "7702".into(), ..f("Papier & Stift", "Druckerpapier, Textmarker, Ordner", 5, 4345, vec![tax(1900, 3651, 694)], Payment::Private) },
        "schweiz" => Fields { currency: "CHF".into(), ..f("Café Seeblick", "Mittagessen", 20, 3480, vec![tax(810, 3219, 261)], Payment::Private) },
        "parken" => f("Parkhaus Messe", "Parken an der Messe", 12, 1800, vec![tax(1900, 1513, 287)], Payment::Cash),
        _ => panic!("there is no sample {name}"),
    }
}

/// The signed code of the till: process type and data as the fiscal law lays down, everything else made up.
pub fn till_code(name: &str) -> Option<&'static str> {
    match name {
        "restaurant" => Some("V0;955002-00;Kassenbeleg-V1;Beleg^18.20_79.50_0.00_0.00_7.30^105.00:Unbar;4471;8913;2027-01-13T19:02:11.000Z;2027-01-13T19:47:03.000Z;ecdsa-plain-SHA256;unixTime;TVVTVEVSU0lHTkFUVVI=;TVVTVEVSU0NITFVFU1NFTA=="),
        "baeckerei" => Some("V0;955002-01;Kassenbeleg-V1;Beleg^3.60_5.60_0.00_0.00_0.00^9.20:Bar;118;301;2027-01-14T06:31:40.000Z;2027-01-14T06:32:02.000Z;ecdsa-plain-SHA256;unixTime;TVVTVEVSU0lHTkFUVVI=;TVVTVEVSU0NITFVFU1NFTA=="),
        _ => None,
    }
}

/// The lines as plain text, as a good text recognition would return them.
pub fn text(s: &Sample) -> String {
    s.lines.iter().filter(|l| **l != "#").map(|l| l.trim_start_matches(['=', '-', '*']).replace('\t', "  ")).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_truth_adds_up() {
        for s in ALL {
            let f = truth(s.name);
            assert_eq!(f.taxes.iter().map(Tax::gross).sum::<i64>() + f.tip.unwrap_or(0), f.gross.unwrap(), "{}", s.name);
            assert!(s.picture.starts_with(&[0xff, 0xd8, 0xff]));
        }
    }
}
