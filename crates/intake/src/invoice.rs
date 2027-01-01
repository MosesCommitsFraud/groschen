//! An electronic invoice as a person wants to see it. Reading its values for the receipt is the server's business.

use roxmltree::{Document, Node};

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Heading(String),
    Value { label: &'static str, text: String },
    /// What was sold: name, amount.
    Item { text: String, amount: String },
}

/// XRechnung and ZUGFeRD, as CII or UBL. None when it is neither.
pub fn values(data: &[u8]) -> Option<Vec<Line>> {
    let text = std::str::from_utf8(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data)).ok()?;
    let doc = Document::parse(text).ok()?;
    let r = doc.root_element();
    match r.tag_name().name() {
        "CrossIndustryInvoice" | "CrossIndustryDocument" => Some(cii(r)),
        "Invoice" | "CreditNote" => Some(ubl(r)),
        _ => None,
    }
}

/// The first element on a path of names; namespaces differ between the versions.
fn at<'a>(n: Node<'a, 'a>, path: &str) -> Option<Node<'a, 'a>> {
    path.split('/').try_fold(n, |n, name| n.children().find(|c| c.tag_name().name() == name))
}

fn all<'a>(n: Node<'a, 'a>, name: &'static str) -> impl Iterator<Item = Node<'a, 'a>> {
    n.children().filter(move |c| c.tag_name().name() == name)
}

fn text(n: Node, path: &str) -> String {
    at(n, path).and_then(|n| n.text()).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "1234.5" → "1.234,50"; what is no number stays as it is.
fn amount(s: &str, currency: &str) -> String {
    let Ok(v) = s.parse::<f64>() else { return s.into() };
    let n = format!("{:.2}", v.abs());
    let (whole, part) = n.split_once('.').unwrap_or((&n, "00"));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    let sign = if v < 0. { "-" } else { "" };
    format!("{sign}{out},{part}\u{a0}{}", if currency == "EUR" { "€" } else { currency })
}

/// "20270113" or "2027-01-13" → "13.01.2027".
fn date(s: &str) -> String {
    let d: String = s.chars().filter(char::is_ascii_digit).collect();
    if d.len() == 8 { format!("{}.{}.{}", &d[6..], &d[4..6], &d[..4]) } else { s.into() }
}

#[derive(Default)]
struct Out(Vec<Line>);

impl Out {
    fn value(&mut self, label: &'static str, text: String) {
        if !text.is_empty() {
            self.0.push(Line::Value { label, text });
        }
    }
    fn sum(&mut self, label: &str, amount: String) {
        if !amount.is_empty() {
            self.0.push(Line::Item { text: label.into(), amount });
        }
    }
    fn head(&mut self, text: &str) {
        self.0.push(Line::Heading(text.into()));
    }
}

fn join(parts: [String; 3]) -> String {
    let [street, code, city] = parts;
    let place = format!("{code} {city}").trim().to_string();
    [street, place].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

fn cii(r: Node) -> Vec<Line> {
    let mut o = Out::default();
    let Some(t) = r.children().find(|c| matches!(c.tag_name().name(), "SupplyChainTradeTransaction" | "SpecifiedSupplyChainTradeTransaction")) else { return o.0 };
    let head = r.children().find(|c| matches!(c.tag_name().name(), "ExchangedDocument" | "HeaderExchangedDocument"));
    let part = |names: [&str; 2]| t.children().find(|c| names.contains(&c.tag_name().name()));
    let (agreement, settlement) = (part(["ApplicableHeaderTradeAgreement", "ApplicableSupplyChainTradeAgreement"]), part(["ApplicableHeaderTradeSettlement", "ApplicableSupplyChainTradeSettlement"]));
    let cur = settlement.map(|s| text(s, "InvoiceCurrencyCode")).unwrap_or_default();
    if let Some(h) = head {
        o.value("Nummer", text(h, "ID"));
        o.value("Datum", date(&text(h, "IssueDateTime/DateTimeString")));
    }
    for (label, name) in [("Von", "SellerTradeParty"), ("An", "BuyerTradeParty")] {
        if let Some(p) = agreement.and_then(|a| at(a, name)) {
            o.value(label, text(p, "Name"));
            o.value("Adresse", join([text(p, "PostalTradeAddress/LineOne"), text(p, "PostalTradeAddress/PostcodeCode"), text(p, "PostalTradeAddress/CityName")]));
        }
    }
    let mut first = true;
    for l in all(t, "IncludedSupplyChainTradeLineItem") {
        if std::mem::take(&mut first) {
            o.head("Positionen");
        }
        let sum = l.descendants().find(|n| n.tag_name().name() == "LineTotalAmount").and_then(|n| n.text()).unwrap_or("").trim().to_string();
        o.0.push(Line::Item { text: text(l, "SpecifiedTradeProduct/Name"), amount: amount(&sum, &cur) });
    }
    if let Some(s) = settlement {
        o.head("Summen");
        let sums = ["SpecifiedTradeSettlementHeaderMonetarySummation", "SpecifiedTradeSettlementMonetarySummation"].iter().find_map(|n| at(s, n));
        if let Some(m) = sums {
            o.sum("Netto", amount(&text(m, "TaxBasisTotalAmount"), &cur));
        }
        for x in all(s, "ApplicableTradeTax") {
            let rate = ["RateApplicablePercent", "ApplicablePercent"].iter().map(|n| text(x, n)).find(|t| !t.is_empty()).unwrap_or_default();
            tax(&mut o, &rate, &text(x, "CalculatedAmount"), &cur);
        }
        if let Some(m) = sums {
            o.sum("Gesamt", amount(&text(m, "GrandTotalAmount"), &cur));
        }
    }
    o.0
}

fn tax(o: &mut Out, rate: &str, value: &str, cur: &str) {
    let rate = rate.trim_end_matches('0').trim_end_matches('.').replace('.', ",");
    let rate = if rate.is_empty() { "0".into() } else { rate };
    o.0.push(Line::Item { text: format!("Steuer {rate}\u{a0}%"), amount: amount(value, cur) });
}

fn ubl(r: Node) -> Vec<Line> {
    let mut o = Out::default();
    let cur = text(r, "DocumentCurrencyCode");
    o.value("Nummer", text(r, "ID"));
    o.value("Datum", date(&text(r, "IssueDate")));
    for (label, name) in [("Von", "AccountingSupplierParty/Party"), ("An", "AccountingCustomerParty/Party")] {
        if let Some(p) = at(r, name) {
            o.value(label, [text(p, "PartyName/Name"), text(p, "PartyLegalEntity/RegistrationName")].into_iter().find(|t| !t.is_empty()).unwrap_or_default());
            o.value("Adresse", join([text(p, "PostalAddress/StreetName"), text(p, "PostalAddress/PostalZone"), text(p, "PostalAddress/CityName")]));
        }
    }
    let mut first = true;
    for l in r.children().filter(|c| matches!(c.tag_name().name(), "InvoiceLine" | "CreditNoteLine")) {
        if std::mem::take(&mut first) {
            o.head("Positionen");
        }
        o.0.push(Line::Item { text: text(l, "Item/Name"), amount: amount(&text(l, "LineExtensionAmount"), &cur) });
    }
    o.head("Summen");
    o.sum("Netto", amount(&text(r, "LegalMonetaryTotal/TaxExclusiveAmount"), &cur));
    for s in at(r, "TaxTotal").into_iter().flat_map(|t| all(t, "TaxSubtotal")) {
        tax(&mut o, &text(s, "TaxCategory/Percent"), &text(s, "TaxAmount"), &cur);
    }
    if let Some(m) = at(r, "LegalMonetaryTotal") {
        o.sum("Gesamt", amount(&text(m, "PayableAmount"), &cur));
    }
    o.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_kinds_are_readable() {
        let cii = r#"<?xml version="1.0"?><rsm:CrossIndustryInvoice xmlns:rsm="a" xmlns:ram="b" xmlns:udt="c"><rsm:ExchangedDocument><ram:ID>RE 17</ram:ID><ram:IssueDateTime><udt:DateTimeString format="102">20270113</udt:DateTimeString></ram:IssueDateTime></rsm:ExchangedDocument>
          <rsm:SupplyChainTradeTransaction><ram:IncludedSupplyChainTradeLineItem><ram:SpecifiedTradeProduct><ram:Name>Papier</ram:Name></ram:SpecifiedTradeProduct><ram:SpecifiedLineTradeSettlement><ram:SpecifiedTradeSettlementLineMonetarySummation><ram:LineTotalAmount>1000.5</ram:LineTotalAmount></ram:SpecifiedTradeSettlementLineMonetarySummation></ram:SpecifiedLineTradeSettlement></ram:IncludedSupplyChainTradeLineItem>
          <ram:ApplicableHeaderTradeAgreement><ram:SellerTradeParty><ram:Name>Papier &amp; Stift</ram:Name><ram:PostalTradeAddress><ram:PostcodeCode>30000</ram:PostcodeCode><ram:LineOne>Ringstraße 1</ram:LineOne><ram:CityName>Musterstadt</ram:CityName></ram:PostalTradeAddress></ram:SellerTradeParty></ram:ApplicableHeaderTradeAgreement>
          <ram:ApplicableHeaderTradeSettlement><ram:InvoiceCurrencyCode>EUR</ram:InvoiceCurrencyCode><ram:ApplicableTradeTax><ram:CalculatedAmount>190.10</ram:CalculatedAmount><ram:RateApplicablePercent>19.00</ram:RateApplicablePercent></ram:ApplicableTradeTax><ram:SpecifiedTradeSettlementHeaderMonetarySummation><ram:GrandTotalAmount>1190.60</ram:GrandTotalAmount></ram:SpecifiedTradeSettlementHeaderMonetarySummation></ram:ApplicableHeaderTradeSettlement></rsm:SupplyChainTradeTransaction></rsm:CrossIndustryInvoice>"#;
        let v = values(cii.as_bytes()).unwrap();
        let value = |label: &str| v.iter().find_map(|l| match l { Line::Value { label: x, text } if *x == label => Some(text.as_str()), _ => None });
        assert_eq!((value("Nummer"), value("Datum"), value("Von")), (Some("RE 17"), Some("13.01.2027"), Some("Papier & Stift")));
        assert_eq!((value("Adresse"), value("An")), (Some("Ringstraße 1, 30000 Musterstadt"), None));
        assert!(v.contains(&Line::Item { text: "Gesamt".into(), amount: "1.190,60\u{a0}€".into() }));
        assert!(v.contains(&Line::Item { text: "Papier".into(), amount: "1.000,50\u{a0}€".into() }));
        assert!(v.contains(&Line::Item { text: "Steuer 19\u{a0}%".into(), amount: "190,10\u{a0}€".into() }));
        let ubl = r#"<Invoice xmlns="x" xmlns:b="y" xmlns:c="z"><b:ID>7</b:ID><b:IssueDate>2027-01-13</b:IssueDate><b:DocumentCurrencyCode>CHF</b:DocumentCurrencyCode><c:LegalMonetaryTotal><b:PayableAmount>-12.5</b:PayableAmount></c:LegalMonetaryTotal></Invoice>"#;
        let v = values(ubl.as_bytes()).unwrap();
        assert!(v.contains(&Line::Item { text: "Gesamt".into(), amount: "-12,50\u{a0}CHF".into() }));
        assert!(values(b"<html/>").is_none() && values(b"kein xml").is_none());
    }
}
