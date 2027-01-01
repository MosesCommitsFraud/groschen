//! What another currency was worth in euros on a day, by the reference rates of the European Central Bank.

use chrono::{Duration, NaiveDate};
use groschen_model::format::digits;
use groschen_model::receipt::Cents;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const HISTORY: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist-90d.xml";
const TODAY: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";
const MAX_SIZE: usize = 5 * 1024 * 1024;
/// There are no rates on weekends and holidays; over Christmas and Easter it is a few days.
const GAP: i64 = 7;

/// Units of a currency for one euro, in millionths, by day. The caller keeps it between readings: the bank only hands
/// out the last 90 days.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rates {
    pub days: BTreeMap<NaiveDate, BTreeMap<String, u64>>,
}

impl Rates {
    /// Adds newer days and keeps the old ones.
    pub fn merge(&mut self, newer: Rates) {
        self.days.extend(newer.days);
    }

    /// The last day there are rates for.
    pub fn until(&self) -> Option<NaiveDate> {
        self.days.keys().next_back().copied()
    }

    /// The rate of the day, or of the last day before that had one.
    pub fn on(&self, currency: &str, date: NaiveDate) -> Option<u64> {
        self.days.range(date - Duration::days(GAP)..=date).next_back()?.1.get(currency).copied().filter(|r| *r > 0)
    }
}

/// Turns an amount into euros; the error is the reason for a doubt.
pub fn to_euro(rates: &Rates, v: Cents, currency: &str, date: NaiveDate) -> Result<Cents, &'static str> {
    if matches!(currency, "" | "EUR") {
        return Ok(v);
    }
    let rate = rates.on(currency, date).ok_or("Kein Wechselkurs für diesen Tag")? as i128;
    // euro cents = amount / 10^digits / (rate / 10^6) * 100
    let (top, bottom) = (v as i128 * 100_000_000, rate * 10i128.pow(digits(currency)));
    Ok(((top.abs() * 2 + bottom) / (bottom * 2) * top.signum()) as Cents)
}

/// Reads the file of the bank.
pub fn parse(xml: &str) -> Option<Rates> {
    let options = roxmltree::ParsingOptions { allow_dtd: false, nodes_limit: 100_000, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(xml, options).ok()?;
    let mut out = Rates::default();
    for day in doc.descendants().filter(|n| n.has_attribute("time")) {
        let date = day.attribute("time")?.parse().ok()?;
        let of = day.children().filter_map(|c| Some((c.attribute("currency")?.to_string(), millionths(c.attribute("rate")?)?)));
        out.days.insert(date, of.collect());
    }
    (!out.days.is_empty()).then_some(out)
}

fn millionths(t: &str) -> Option<u64> {
    let (w, f) = t.split_once('.').unwrap_or((t, ""));
    if w.len() > 9 || f.len() > 6 {
        return None;
    }
    format!("{w}{f:0<6}").parse().ok()
}

/// Fetches the last 90 days. Once a day is enough, in the afternoon: the bank publishes at about 16:00.
pub async fn fetch_rates() -> Result<Rates, String> {
    let mut all = fetch(HISTORY).await?;
    // the long file is sometimes a day behind
    if let Ok(today) = fetch(TODAY).await {
        all.merge(today);
    }
    Ok(all)
}

async fn fetch(url: &str) -> Result<Rates, String> {
    groschen_link::net::init_tls();
    let fail = |e: reqwest::Error| format!("Die Wechselkurse sind nicht erreichbar ({e}).");
    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(30)).build().map_err(fail)?;
    let mut res = http.get(url).send().await.and_then(|r| r.error_for_status()).map_err(fail)?;
    let mut body = vec![];
    while let Some(c) = res.chunk().await.map_err(fail)? {
        body.extend_from_slice(&c);
        if body.len() > MAX_SIZE {
            return Err("Die Datei mit den Wechselkursen ist zu groß.".into());
        }
    }
    parse(&String::from_utf8_lossy(&body)).ok_or_else(|| "Die Datei mit den Wechselkursen ist nicht lesbar.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"<?xml version="1.0" encoding="UTF-8"?><gesmes:Envelope xmlns:gesmes="http://www.gesmes.org/xml/2002-08-01" xmlns="http://www.ecb.int/vocabulary/2002-08-01/eurofxref"><gesmes:subject>Reference rates</gesmes:subject><Cube><Cube time="2027-01-20"><Cube currency="CHF" rate="0.9412"/><Cube currency="JPY" rate="163.05"/></Cube><Cube time="2027-01-15"><Cube currency="CHF" rate="0.94"/></Cube></Cube></gesmes:Envelope>"#;

    /// Needs the network: `cargo test -p groschen-reading bank -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn the_real_bank() {
        let r = fetch_rates().await.unwrap();
        assert!(r.days.len() > 50 && r.on("USD", r.until().unwrap()).is_some(), "{} {:?}", r.days.len(), r.until());
    }

    #[test]
    fn worth_in_euros() {
        let r = parse(FILE).unwrap();
        let d = |d| NaiveDate::from_ymd_opt(2027, 1, d).unwrap();
        // 34.80 / 0.9412 = 36.9741
        assert_eq!(to_euro(&r, 3480, "CHF", d(20)), Ok(3697));
        // a Sunday has the rate of the Friday before
        assert_eq!(to_euro(&r, 9400, "CHF", d(17)), Ok(10000));
        assert_eq!(to_euro(&r, 16305, "JPY", d(20)), Ok(10000));
        assert_eq!(to_euro(&r, -9400, "CHF", d(15)), Ok(-10000));
        assert_eq!(to_euro(&r, 500, "EUR", d(1)), Ok(500));
        for (c, day) in [("CHF", d(14)), ("XXX", d(20)), ("JPY", d(16)), ("CHF", d(28))] {
            assert!(to_euro(&r, 100, c, day).is_err(), "{c} {day}");
        }
        assert!(parse("<html/>").is_none() && parse("").is_none());
    }
}
