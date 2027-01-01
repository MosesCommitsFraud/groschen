//! Electronic invoices: XRechnung and ZUGFeRD/Factur-X, as CII or UBL. Their values are exact, no AI needed.

use chrono::NaiveDate;
use groschen_model::format::digits;
use groschen_model::receipt::{Cents, Payment, Tax};
use roxmltree::{Document, Node, ParsingOptions};

const MAX_SIZE: usize = 10 * 1024 * 1024;
const MAX_NODES: u32 = 300_000;
const MAX_DEPTH: usize = 100;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Invoice {
    pub merchant: String,
    pub number: String,
    pub date: Option<NaiveDate>,
    /// Negative for a credit note.
    pub gross: Cents,
    pub taxes: Vec<Tax>,
    pub currency: String,
    pub payment: Payment,
    /// What was sold, in the order of the invoice.
    pub items: Vec<String>,
    pub recipient: String,
    pub tax_number: String,
}

/// None when it is not an invoice, or has no total.
pub fn parse(data: &[u8]) -> Option<Invoice> {
    if data.len() > MAX_SIZE {
        return None;
    }
    let text = decode(data)?;
    if depth(&text) > MAX_DEPTH {
        return None;
    }
    // without DTD there are no entities that could blow up
    let doc = Document::parse_with_options(&text, ParsingOptions { allow_dtd: false, nodes_limit: MAX_NODES, ..Default::default() }).ok()?;
    let root = doc.root_element();
    match root.tag_name().name() {
        "CrossIndustryInvoice" | "CrossIndustryDocument" => cii(root),
        "Invoice" | "CreditNote" => ubl(root),
        _ => None,
    }
}

fn decode(data: &[u8]) -> Option<String> {
    let wide = |f: fn([u8; 2]) -> u16| char::decode_utf16(data[2..].as_chunks::<2>().0.iter().map(|c| f(*c))).collect::<Result<String, _>>().ok();
    match data {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        // old programs say UTF-8 and write something else
        _ => Some(String::from_utf8(data.to_vec()).unwrap_or_else(|e| e.into_bytes().iter().map(|b| *b as char).collect())),
    }
}

/// How deep the elements are nested, seen from outside: the parser itself should not find out.
fn depth(t: &str) -> usize {
    let (mut now, mut most) = (0usize, 0);
    let b = t.as_bytes();
    for (i, _) in t.match_indices('<') {
        match b.get(i + 1) {
            Some(b'/') => now = now.saturating_sub(1),
            Some(b'!' | b'?') | None => {}
            _ => {
                let end = t[i..].find('>').map_or(t.len(), |e| i + e);
                if b[end - 1] != b'/' {
                    now += 1;
                    most = most.max(now);
                }
            }
        }
    }
    most
}

/// The first child on a path of names; the namespaces differ between versions, the names do not.
fn at<'a>(n: Node<'a, 'a>, path: &[&str]) -> Option<Node<'a, 'a>> {
    path.iter().try_fold(n, |n, name| n.children().find(|c| c.tag_name().name() == *name))
}

fn text(n: Node, path: &[&str]) -> String {
    let t = at(n, path).and_then(|n| n.text().map(str::to_string)).unwrap_or_default();
    t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(500).collect()
}

/// "1234.5" → 123450, rounded when there are more digits than the currency has.
fn cents(t: &str, currency: &str) -> Option<Cents> {
    let t = t.trim();
    let (neg, t) = t.strip_prefix('-').map_or((false, t.trim_start_matches('+')), |t| (true, t));
    let (w, f) = t.split_once('.').unwrap_or((t, ""));
    let d = digits(currency) as usize;
    if w.len() > 10 || w.is_empty() && f.is_empty() || !w.bytes().chain(f.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v: Cents = format!("{w}{}", f.chars().chain(std::iter::repeat('0')).take(d).collect::<String>()).parse().ok()?;
    let v = v + Cents::from(f.as_bytes().get(d).is_some_and(|b| *b >= b'5'));
    Some(if neg { -v } else { v })
}

fn payment(code: &str) -> Payment {
    match code {
        "10" => Payment::Cash,
        "48" | "54" | "55" => Payment::Private,
        "30" | "31" | "42" | "58" => Payment::Invoice,
        _ => Payment::Unknown,
    }
}

/// The parts of a name that stand alone: "Name" or, if missing, another field.
fn first(list: [String; 2]) -> String {
    list.into_iter().find(|s| !s.is_empty()).unwrap_or_default()
}

fn finish(mut i: Invoice, credit: bool) -> Option<Invoice> {
    i.items.truncate(20);
    i.taxes.retain(|t| t.net != 0 || t.tax != 0);
    if credit && i.gross > 0 {
        i.gross = -i.gross;
        i.taxes.iter_mut().for_each(|t| (t.net, t.tax) = (-t.net, -t.tax));
    }
    (i.gross != 0 || !i.taxes.is_empty()).then_some(i)
}

/// The rate of a total that only says net and tax: one of the usual ones, if it fits to the cent.
pub fn rate_of(net: Cents, tax: Cents) -> Option<u32> {
    [1900, 700, 2000, 1000, 1300, 810, 260, 380, 2100, 550, 0].into_iter().find(|r| (net * *r as i64 - tax * 10_000).abs() <= 10_000 && (*r > 0 || tax == 0))
}

fn cii(root: Node) -> Option<Invoice> {
    let any = |names: [&str; 2]| names.iter().find_map(|n| at(root, &[n]));
    let head = any(["ExchangedDocument", "HeaderExchangedDocument"])?;
    let deal = any(["SupplyChainTradeTransaction", "SpecifiedSupplyChainTradeTransaction"])?;
    let part = |names: [&str; 2]| names.iter().find_map(|n| at(deal, &[n]));
    let agreement = part(["ApplicableHeaderTradeAgreement", "ApplicableSupplyChainTradeAgreement"])?;
    let settle = part(["ApplicableHeaderTradeSettlement", "ApplicableSupplyChainTradeSettlement"])?;
    let sums = ["SpecifiedTradeSettlementHeaderMonetarySummation", "SpecifiedTradeSettlementMonetarySummation"].iter().find_map(|n| at(settle, &[n]))?;
    let currency = text(settle, &["InvoiceCurrencyCode"]).to_ascii_uppercase();
    let money = |n: Node, name: &str| cents(&text(n, &[name]), &currency);
    let gross = money(sums, "GrandTotalAmount")?;
    let mut taxes: Vec<Tax> = settle
        .children()
        .filter(|n| n.tag_name().name() == "ApplicableTradeTax")
        .filter_map(|t| {
            let rate = first([text(t, &["RateApplicablePercent"]), text(t, &["ApplicablePercent"])]);
            Some(Tax { rate: if rate.is_empty() { 0 } else { crate::text::percent(&rate)? }, net: money(t, "BasisAmount")?, tax: money(t, "CalculatedAmount")? })
        })
        .collect();
    // the smallest profiles only have the totals
    if taxes.is_empty()
        && let (Some(net), Some(tax)) = (money(sums, "TaxBasisTotalAmount"), money(sums, "TaxTotalAmount"))
        && let Some(rate) = rate_of(net, tax)
    {
        taxes.push(Tax { rate, net, tax });
    }
    let day = text(head, &["IssueDateTime", "DateTimeString"]);
    let seller = at(agreement, &["SellerTradeParty"]);
    let items = deal.children().filter(|n| n.tag_name().name() == "IncludedSupplyChainTradeLineItem").map(|n| text(n, &["SpecifiedTradeProduct", "Name"])).filter(|s| !s.is_empty()).collect();
    let i = Invoice {
        merchant: seller.map(|s| text(s, &["Name"])).unwrap_or_default(),
        number: text(head, &["ID"]),
        date: NaiveDate::parse_from_str(&day, "%Y%m%d").or(NaiveDate::parse_from_str(&day, "%Y-%m-%d")).ok(),
        gross,
        taxes,
        payment: payment(&text(settle, &["SpecifiedTradeSettlementPaymentMeans", "TypeCode"])),
        items,
        recipient: text(agreement, &["BuyerTradeParty", "Name"]),
        tax_number: seller.map(|s| text(s, &["SpecifiedTaxRegistration", "ID"])).unwrap_or_default(),
        currency,
    };
    finish(i, text(head, &["TypeCode"]) == "381")
}

fn ubl(root: Node) -> Option<Invoice> {
    let currency = text(root, &["DocumentCurrencyCode"]).to_ascii_uppercase();
    let money = |n: Node, name: &str| cents(&text(n, &[name]), &currency);
    let gross = money(at(root, &["LegalMonetaryTotal"])?, "TaxInclusiveAmount").or_else(|| money(at(root, &["LegalMonetaryTotal"])?, "PayableAmount"))?;
    // a second one may give the tax in another currency, without the rates
    let taxes = root
        .children()
        .filter(|n| n.tag_name().name() == "TaxTotal")
        .flat_map(|t| t.children().filter(|n| n.tag_name().name() == "TaxSubtotal"))
        .filter_map(|t| {
            let rate = text(t, &["TaxCategory", "Percent"]);
            Some(Tax { rate: if rate.is_empty() { 0 } else { crate::text::percent(&rate)? }, net: money(t, "TaxableAmount")?, tax: money(t, "TaxAmount")? })
        })
        .collect();
    let party = |who: &str| at(root, &[who, "Party"]).map(|p| first([text(p, &["PartyName", "Name"]), text(p, &["PartyLegalEntity", "RegistrationName"])])).unwrap_or_default();
    let i = Invoice {
        merchant: party("AccountingSupplierParty"),
        number: text(root, &["ID"]),
        date: text(root, &["IssueDate"]).get(..10).and_then(|d| d.parse().ok()),
        gross,
        taxes,
        payment: payment(&text(root, &["PaymentMeans", "PaymentMeansCode"])),
        items: root.children().filter(|n| matches!(n.tag_name().name(), "InvoiceLine" | "CreditNoteLine")).map(|n| text(n, &["Item", "Name"])).filter(|s| !s.is_empty()).collect(),
        recipient: party("AccountingCustomerParty"),
        tax_number: text(root, &["AccountingSupplierParty", "Party", "PartyTaxScheme", "CompanyID"]),
        currency,
    };
    finish(i, root.tag_name().name() == "CreditNote" || text(root, &["InvoiceTypeCode"]) == "381")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bombs_and_nonsense_do_no_harm() {
        let bomb = r#"<?xml version="1.0"?><!DOCTYPE l [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;">]><Invoice>&b;</Invoice>"#;
        let deep = format!("{}{}", "<Invoice>".repeat(500_000), "</Invoice>".repeat(500_000));
        let wide = format!("<Invoice>{}</Invoice>", "<a/>".repeat(400_000));
        for t in [bomb, &deep, &wide, "", "<Invoice/>", "<a", "<html></html>"] {
            assert_eq!(parse(t.as_bytes()), None);
        }
        assert_eq!(parse(&vec![b' '; MAX_SIZE + 1]), None);
    }

    #[test]
    fn amounts_of_the_standard() {
        for (t, v) in [("1234.5", 123450), ("-7", -700), ("0.005", 1), ("12.3449", 1234)] {
            assert_eq!(cents(t, "EUR"), Some(v), "{t}");
        }
        assert_eq!((cents("1,5", "EUR"), cents("", "EUR"), cents("100.00", "JPY")), (None, None, Some(100)));
        assert_eq!((rate_of(10000, 1900), rate_of(9999, 700), rate_of(10000, 1234)), (Some(1900), Some(700), None));
    }

    #[test]
    fn other_encodings() {
        let x = "<Invoice xmlns='u'><ID>Ä1</ID><DocumentCurrencyCode>EUR</DocumentCurrencyCode><LegalMonetaryTotal><TaxInclusiveAmount>5.00</TaxInclusiveAmount></LegalMonetaryTotal></Invoice>";
        let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain(x.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let latin: Vec<u8> = x.chars().map(|c| c as u8).collect();
        for d in [x.as_bytes(), &wide, &latin] {
            let i = parse(d).unwrap();
            assert_eq!((i.number.as_str(), i.gross), ("Ä1", 500));
        }
    }
}
