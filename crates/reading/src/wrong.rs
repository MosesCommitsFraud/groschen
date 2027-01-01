//! The AI reads wrongly in every way one can think of: no wrong amount may pass without a mark.

use crate::common::*;
use crate::read::{Ai, read};
use groschen_link::ai::{AiAnswer, AiError, Question};
use groschen_model::rules;
use groschen_model::receipt::Cents;
use groschen_model::{Field, Tax, format};
use groschen_samples::{ALL, Sample, till_code, truth};
use serde_json::{Value, json};
use std::collections::BTreeSet;

struct Script {
    main: Value,
    lines: Value,
}

impl Ai for Script {
    async fn answer(&self, q: &Question) -> Result<AiAnswer, AiError> {
        let data = if q.task == "lines" { &self.lines } else { &self.main };
        Ok(AiAnswer { data: data.clone(), model: "test".into(), structured: true })
    }
}

/// A picture with nothing on it: here only the answers matter.
fn blank() -> Vec<u8> {
    let mut out = std::io::Cursor::new(vec![]);
    image::RgbImage::from_pixel(40, 60, image::Rgb([250; 3])).write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

/// Everything that could be taken for the total: other numbers on the paper, swapped, wrong and lost digits.
fn wrong_amounts(text: &str, right: Cents) -> BTreeSet<Cents> {
    let mut out = BTreeSet::new();
    for w in text.split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ','))) {
        out.extend(format::parse_amount(w, "EUR"));
    }
    let d = right.to_string().into_bytes();
    let mut add = |d: &[u8]| out.extend(std::str::from_utf8(d).unwrap().parse::<Cents>());
    for i in 0..d.len() {
        for by in [1, 3, 5, 9] {
            let mut x = d.clone();
            x[i] = b'0' + (x[i] - b'0' + by) % 10;
            add(&x);
        }
        if i > 0 {
            let mut x = d.clone();
            x.swap(i - 1, i);
            add(&x);
        }
        let mut x = d.clone();
        x.remove(i);
        add(&x);
    }
    out.extend([right * 10, right * 100, right + 1, right - 1]);
    out.retain(|v| *v != right && *v > 0);
    out
}

/// The wrong amount with taxes left as they are, made to fit, and left out.
fn answers(name: &str, wrong: Cents) -> Vec<Value> {
    let t = truth(name);
    let m = |v| format::amount(v, "EUR");
    let mut kept = good(name);
    kept["gross"] = json!(m(wrong));
    let mut no_tip = kept.clone();
    no_tip["tip"] = json!("");
    let fit = Tax::from_gross(t.taxes[0].rate, wrong);
    let mut fitting = no_tip.clone();
    fitting["taxes"] = json!([{ "rate": format::rate(fit.rate), "net": m(fit.net), "tax": m(fit.tax) }]);
    let mut without = no_tip.clone();
    without["taxes"] = json!([]);
    // and the place it claims to have read it from
    let mut literal = fitting.clone();
    literal["gross_text"] = json!(format!("SUMME {}", m(wrong)));
    vec![kept, no_tip, fitting, without, literal]
}

#[derive(Default, Debug)]
struct Count {
    tried: usize,
    passed: Vec<String>,
}

/// Runs every wrong answer; `copy` says what the second look at the picture sees.
async fn count(samples: &[&'static Sample], text_of: fn(&Sample) -> String, with_text: bool, with_code: bool, copy: impl Fn(&str, Cents, Cents) -> String) -> Count {
    let mut out = Count::default();
    let ctx = ctx();
    for s in samples {
        let text = text_of(s);
        let right = truth(s.name).gross.unwrap();
        for wrong in wrong_amounts(&text, right) {
            for a in answers(s.name, wrong) {
                let mut disk = Disk::default();
                let mut f = disk.put("x.jpg", "image/jpeg", &blank());
                if with_text {
                    f.text = text.clone();
                }
                if with_code {
                    f.codes = till_code(s.name).map(String::from).into_iter().collect();
                }
                let ai = Script { main: a.clone(), lines: copied(&copy(&text, right, wrong)) };
                let r = receipt(f);
                let found = read(&r, &disk, &ctx, Some(&ai)).await.unwrap();
                let r = rules::take(&r, &found, 1, &ctx.lists).0;
                out.tried += 1;
                if r.fields.gross != Some(right) && r.marks[&Field::Gross].doubt.is_empty() {
                    out.passed.push(format!("{} {} {a}", s.name, format::amount(wrong, "EUR")));
                }
            }
        }
    }
    out
}

fn swapped(text: &str, right: Cents, wrong: Cents) -> String {
    let m = |v| format::amount(v, "EUR");
    text.replace(&m(right), &m(wrong)).replace(&m(right).replace(',', "."), &m(wrong).replace(',', "."))
}

#[tokio::test]
async fn text_shows_every_wrong_amount() {
    let c = count(&ALL, groschen_samples::text, true, false, |_, _, _| String::new()).await;
    println!("with text: {} wrong answers, {} passed", c.tried, c.passed.len());
    assert!(c.tried > 1000 && c.passed.is_empty(), "{:#?}", c.passed);
}

#[tokio::test]
async fn the_code_of_the_till_shows_every_wrong_amount() {
    let c = count(&[&groschen_samples::MEAL, &groschen_samples::BAKERY], groschen_samples::text, false, true, |_, _, _| String::new()).await;
    println!("with code: {} wrong answers, {} passed", c.tried, c.passed.len());
    assert!(c.tried > 200 && c.passed.is_empty(), "{:#?}", c.passed);
}

#[tokio::test]
async fn a_second_look_shows_wrong_amounts() {
    // it copies rightly
    let c = count(&ALL, groschen_samples::text, false, false, |t, _, _| t.into()).await;
    println!("picture only, copied rightly: {} wrong answers, {} passed", c.tried, c.passed.len());
    assert!(c.tried > 1000 && c.passed.is_empty(), "{:#?}", c.passed);
    // it says nothing
    let c = count(&ALL, groschen_samples::text, false, false, |_, _, _| String::new()).await;
    println!("picture only, nothing copied: {} wrong answers, {} passed", c.tried, c.passed.len());
    assert!(c.passed.is_empty(), "{:#?}", c.passed);
}

/// The paper without a word about tax, as abroad or from a small shop.
fn without_tax(s: &Sample) -> String {
    let tax = ["%", "MwSt", "MWST", "Netto", "netto"];
    groschen_samples::text(s).lines().filter(|l| !tax.iter().any(|t| l.contains(t))).collect::<Vec<_>>().join("\n")
}

#[tokio::test]
async fn no_tax_on_it_is_no_reason_for_a_doubt() {
    for s in ALL {
        let text = without_tax(s);
        let mut a = good(s.name);
        a["taxes"] = json!([]);
        for with_text in [true, false] {
            let mut disk = Disk::default();
            let mut f = disk.put("x.jpg", "image/jpeg", &blank());
            f.text = if with_text { text.clone() } else { String::new() };
            let ai = Script { main: a.clone(), lines: copied(&text) };
            let found = read(&receipt(f), &disk, &ctx(), Some(&ai)).await.unwrap();
            let doubts: Vec<_> = found.values.iter().filter(|(_, m)| !m.doubt.is_empty()).collect();
            // without the text of a device somebody has to compare the total, whatever the tax
            let compare = !with_text && matches!(doubts[..], [(_, m)] if m.doubt == "Bitte mit dem Beleg vergleichen");
            assert!(doubts.is_empty() || compare, "{} {with_text}: {doubts:?}", s.name);
        }
    }
}

/// Text recognition often returns the right column as lines of its own.
fn split(s: &Sample) -> String {
    groschen_samples::text(s).split("  ").map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

#[tokio::test]
async fn columns_in_lines_of_their_own() {
    for s in ALL {
        let mut disk = Disk::default();
        let mut f = disk.put("x.jpg", "image/jpeg", &blank());
        f.text = split(s);
        let ai = Script { main: good(s.name), lines: json!({}) };
        let found = read(&receipt(f), &disk, &ctx(), Some(&ai)).await.unwrap();
        let doubts: Vec<_> = found.values.iter().filter(|(_, m)| !m.doubt.is_empty()).collect();
        assert!(doubts.is_empty(), "{}: {doubts:?}\n{}", s.name, split(s));
    }
    let c = count(&ALL, split, true, false, |_, _, _| String::new()).await;
    println!("with text in split columns: {} wrong answers, {} passed", c.tried, c.passed.len());
    assert!(c.tried > 1000 && c.passed.is_empty(), "{:#?}", c.passed);
}

/// Date, currency and tax, with the text of the device next to the picture.
#[tokio::test]
async fn the_other_values_that_matter() {
    let mut tried = [0; 3];
    let mut passed = vec![];
    for s in ALL {
        let t = truth(s.name);
        let day = t.date.unwrap();
        let mut wrong: Vec<(Field, Value)> = vec![];
        for by in [-365, -31, -10, -3, -2, -1, 1, 2, 3, 10, 31] {
            wrong.push((Field::Date, json!({ "date": (day + chrono::Duration::days(by)).to_string() })));
        }
        wrong.extend(crate::text::dates(&groschen_samples::text(s)).iter().filter(|d| d.date != day).map(|d| (Field::Date, json!({ "date": d.date.to_string() }))));
        wrong.extend(["USD", "GBP", "CHF", "EUR", "SEK"].iter().filter(|c| **c != if t.currency.is_empty() { "EUR" } else { &t.currency }).map(|c| (Field::Currency, json!({ "currency": c, "currency_text": "" }))));
        for (i, x) in t.taxes.iter().enumerate() {
            for (key, v) in [("tax", x.tax + 10), ("tax", x.tax * 10), ("tax", x.net), ("net", x.net + 100), ("net", x.net - 1000)] {
                let mut taxes = good(s.name)["taxes"].clone();
                taxes[i][key] = json!(format::amount(v, "EUR"));
                wrong.push((Field::Taxes, json!({ "taxes": taxes })));
            }
            let mut taxes = good(s.name)["taxes"].clone();
            taxes[i]["rate"] = json!(if x.rate == 1900 { "7" } else { "19" });
            wrong.push((Field::Taxes, json!({ "taxes": taxes })));
        }
        for (field, change) in wrong {
            let mut a = good(s.name);
            change.as_object().unwrap().iter().for_each(|(k, v)| a[k] = v.clone());
            let mut disk = Disk::default();
            let mut f = disk.put("x.jpg", "image/jpeg", &blank());
            f.text = groschen_samples::text(s);
            let r = receipt(f);
            let found = read(&r, &disk, &ctx(), Some(&Script { main: a, lines: json!({}) })).await.unwrap();
            let r = rules::take(&r, &found, 1, &ctx().lists).0;
            tried[match field { Field::Date => 0, Field::Currency => 1, _ => 2 }] += 1;
            let right = match field {
                Field::Date => r.fields.date == t.date,
                Field::Currency => r.fields.currency == t.currency,
                _ => r.fields.taxes == t.taxes,
            };
            if !right && r.marks[&field].doubt.is_empty() {
                passed.push(format!("{} {change}", s.name));
            }
        }
    }
    println!("wrong dates, currencies, taxes: {tried:?}, {} passed", passed.len());
    assert!(passed.is_empty(), "{passed:#?}");
}

#[tokio::test]
async fn without_tax_the_labels_have_to_do() {
    let c = count(&ALL, without_tax, true, false, |_, _, _| String::new()).await;
    println!("with text, no tax on it: {} wrong answers, {} passed", c.tried, c.passed.len());
    assert!(c.tried > 1000 && c.passed.is_empty(), "{:#?}", c.passed);
    let c = count(&ALL, without_tax, false, false, |t, _, _| t.into()).await;
    println!("picture only, no tax on it, copied rightly: {} wrong answers, {} passed", c.tried, c.passed.len());
    assert!(c.passed.is_empty(), "{:#?}", c.passed);
    let c = count(&ALL, without_tax, false, false, swapped).await;
    println!("picture only, no tax on it, same mistake in both looks: {} wrong answers, {} passed", c.tried, c.passed.len());
    assert!(c.passed.is_empty(), "{:#?}", c.passed);
}

/// Nothing on the paper can show this, so a total that only the AI has seen is always marked.
#[tokio::test]
async fn the_same_mistake_twice() {
    let c = count(&ALL, groschen_samples::text, false, false, swapped).await;
    println!("picture only, same mistake in both looks: {} wrong answers, {} passed", c.tried, c.passed.len());
    assert!(c.tried > 1000 && c.passed.is_empty(), "{:#?}", c.passed);
}
