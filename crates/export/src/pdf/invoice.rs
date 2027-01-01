//! Electronic invoices are XML: here they become something a person can read.

use super::canvas::Style;
use super::font::Font;
use super::table::{BODY, Flow, SMALL, Table, cell, left, pairs, right};
use roxmltree::{Document, Node, ParsingOptions};

const MAX_SIZE: usize = 10 * 1024 * 1024;
const MAX_DEPTH: usize = 100;
const MAX_LINES: usize = 2_000;

#[derive(Debug, Default, PartialEq)]
pub struct Shown {
    pub title: String,
    pub head: Vec<(String, String)>,
    /// Quantity, text, details, price, amount.
    pub lines: Vec<[String; 5]>,
    /// Rate, net, tax.
    pub taxes: Vec<[String; 3]>,
    pub sums: Vec<(String, String)>,
    pub notes: Vec<String>,
}

pub fn read(data: &[u8]) -> Option<Shown> {
    if data.len() > MAX_SIZE {
        return None;
    }
    let text = decode(data)?;
    if depth(&text) > MAX_DEPTH {
        return None;
    }
    // without DTD there are no entities that could blow up
    let doc = Document::parse_with_options(&text, ParsingOptions { allow_dtd: false, nodes_limit: 300_000, ..Default::default() }).ok()?;
    let root = doc.root_element();
    let s = match root.tag_name().name() {
        "CrossIndustryInvoice" => cii(root),
        "Invoice" | "CreditNote" if at(root, "LegalMonetaryTotal").is_some() => ubl(root),
        _ => anything(root),
    };
    (!s.head.is_empty() || !s.lines.is_empty() || !s.sums.is_empty()).then_some(s)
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

/// How deep the elements are nested; the parser itself should not find out.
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

/// The first one on a path "A/B/C"; names without their namespace.
fn at<'a>(n: Node<'a, 'a>, path: &str) -> Option<Node<'a, 'a>> {
    path.split('/').try_fold(n, |n, name| n.children().find(|c| c.tag_name().name() == name))
}

fn all<'a>(n: Node<'a, 'a>, name: &'a str) -> impl Iterator<Item = Node<'a, 'a>> {
    n.children().filter(move |c| c.tag_name().name() == name)
}

fn text(n: Node, path: &str) -> String {
    at(n, path).map(own).unwrap_or_default()
}

fn own(n: Node) -> String {
    n.text().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(1_000).collect()
}

/// "2027-01-15" and "20270115" as people write it.
fn day(s: &str) -> String {
    let d = chrono::NaiveDate::parse_from_str(s, "%Y%m%d").or_else(|_| chrono::NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d"));
    d.map(groschen_model::format::date).unwrap_or_else(|_| s.into())
}

/// "1234.5" → "1.234,50". What is no number stays as it is; no digit gets lost.
fn number(s: &str, least: usize) -> String {
    let (sign, t) = s.strip_prefix('-').map_or(("", s.trim_start_matches('+')), |t| ("−", t));
    let (w, f) = t.split_once('.').unwrap_or((t, ""));
    if w.is_empty() || !w.bytes().chain(f.bytes()).all(|b| b.is_ascii_digit()) {
        return s.into();
    }
    let w = Some(w.trim_start_matches('0')).filter(|w| !w.is_empty()).unwrap_or("0");
    let mut out = String::from(sign);
    for (i, c) in w.chars().enumerate() {
        if i > 0 && (w.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    let f = f.trim_end_matches('0');
    if !f.is_empty() || least > 0 {
        out.push_str(&format!(",{f:0<least$}"));
    }
    out
}

fn amount(s: &str, currency: &str) -> String {
    if s.is_empty() { String::new() } else { format!("{}\u{a0}{}", number(s, groschen_model::format::digits(currency) as usize), if currency == "EUR" { "€" } else { currency }) }
}

fn percent(s: &str) -> String {
    if s.is_empty() { String::new() } else { format!("{}\u{a0}%", number(s, 0)) }
}

fn join(parts: impl IntoIterator<Item = String>, with: &str) -> String {
    parts.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(with)
}

/// The codes of UN/ECE that occur on invoices here; others stay codes.
fn unit(code: &str) -> &str {
    match code {
        "C62" | "H87" | "EA" | "NAR" | "XPP" => "Stück",
        "HUR" => "Std.",
        "DAY" => "Tage",
        "MON" => "Monate",
        "MIN" => "Min.",
        "KMT" => "km",
        "MTR" => "m",
        "MTK" => "m²",
        "KGM" => "kg",
        "LTR" => "l",
        "KWH" => "kWh",
        "LS" => "pauschal",
        c => c,
    }
}

fn kind(code: &str) -> &'static str {
    match code {
        "381" => "Gutschrift",
        "384" => "Rechnungskorrektur",
        "326" => "Teilrechnung",
        "389" => "Gutschrift im Abrechnungsverfahren",
        _ => "Rechnung",
    }
}

fn push(list: &mut Vec<(String, String)>, label: &str, value: String) {
    if !value.trim().is_empty() {
        list.push((label.into(), value));
    }
}

fn cii(root: Node) -> Shown {
    let mut s = Shown { title: format!("{} {}", kind(&text(root, "ExchangedDocument/TypeCode")), text(root, "ExchangedDocument/ID")), ..Default::default() };
    let Some(deal) = at(root, "SupplyChainTradeTransaction") else { return s };
    let settle = at(deal, "ApplicableHeaderTradeSettlement");
    let currency = settle.map(|n| text(n, "InvoiceCurrencyCode")).unwrap_or_default();
    let party = |who: &str| {
        at(deal, "ApplicableHeaderTradeAgreement").and_then(|n| at(n, who)).map(|p| {
            let a = at(p, "PostalTradeAddress");
            let a = a.map(|a| join([text(a, "LineOne"), text(a, "LineTwo"), join([text(a, "PostcodeCode"), text(a, "CityName")], " ")], ", ")).unwrap_or_default();
            (join([text(p, "Name"), a], ", "), join(all(p, "SpecifiedTaxRegistration").map(|t| text(t, "ID")), ", "))
        })
    };
    push(&mut s.head, "Datum", day(&text(root, "ExchangedDocument/IssueDateTime/DateTimeString")));
    if let Some((who, tax)) = party("SellerTradeParty") {
        push(&mut s.head, "Von", who);
        push(&mut s.head, "Steuernummer", tax);
    }
    if let Some((who, _)) = party("BuyerTradeParty") {
        push(&mut s.head, "An", who);
    }
    push(&mut s.head, "Bestellung", text(deal, "ApplicableHeaderTradeAgreement/BuyerOrderReferencedDocument/IssuerAssignedID"));
    push(&mut s.head, "Geliefert", day(&text(deal, "ApplicableHeaderTradeDelivery/ActualDeliverySupplyChainEvent/OccurrenceDateTime/DateTimeString")));
    for l in all(deal, "IncludedSupplyChainTradeLineItem").take(MAX_LINES) {
        let count = at(l, "SpecifiedLineTradeDelivery/BilledQuantity");
        s.lines.push([
            count.map(|q| join([number(&own(q), 0), unit(q.attribute("unitCode").unwrap_or("")).into()], "\u{a0}")).unwrap_or_default(),
            text(l, "SpecifiedTradeProduct/Name"),
            join([text(l, "SpecifiedTradeProduct/Description"), percent(&text(l, "SpecifiedLineTradeSettlement/ApplicableTradeTax/RateApplicablePercent"))], " · "),
            amount(&text(l, "SpecifiedLineTradeAgreement/NetPriceProductTradePrice/ChargeAmount"), &currency),
            amount(&text(l, "SpecifiedLineTradeSettlement/SpecifiedTradeSettlementLineMonetarySummation/LineTotalAmount"), &currency),
        ]);
    }
    if let Some(n) = settle {
        for t in all(n, "ApplicableTradeTax") {
            s.taxes.push([percent(&text(t, "RateApplicablePercent")), amount(&text(t, "BasisAmount"), &currency), amount(&text(t, "CalculatedAmount"), &currency)]);
            push_note(&mut s.notes, text(t, "ExemptionReason"));
        }
        if let Some(m) = at(n, "SpecifiedTradeSettlementHeaderMonetarySummation") {
            for (label, name) in [("Zuschläge", "ChargeTotalAmount"), ("Abzüge", "AllowanceTotalAmount"), ("Netto", "TaxBasisTotalAmount"), ("Steuer", "TaxTotalAmount"), ("Brutto", "GrandTotalAmount"), ("Angezahlt", "TotalPrepaidAmount"), ("Zu zahlen", "DuePayableAmount")] {
                sum(&mut s.sums, label, &text(m, name), &currency);
            }
        }
        for p in all(n, "SpecifiedTradeSettlementPaymentMeans") {
            push(&mut s.head, "Konto", text(p, "PayeePartyCreditorFinancialAccount/IBANID"));
        }
        for t in all(n, "SpecifiedTradePaymentTerms") {
            push(&mut s.head, "Fällig", day(&text(t, "DueDateDateTime/DateTimeString")));
            push_note(&mut s.notes, text(t, "Description"));
        }
    }
    for n in at(root, "ExchangedDocument").into_iter().flat_map(|d| all(d, "IncludedNote")) {
        push_note(&mut s.notes, text(n, "Content"));
    }
    s
}

fn ubl(root: Node) -> Shown {
    let credit = root.tag_name().name() == "CreditNote";
    let mut s = Shown { title: format!("{} {}", if credit { "Gutschrift" } else { kind(&text(root, "InvoiceTypeCode")) }, text(root, "ID")), ..Default::default() };
    let currency = text(root, "DocumentCurrencyCode");
    let party = |who: &str| {
        at(root, who).and_then(|n| at(n, "Party")).map(|p| {
            let name = Some(text(p, "PartyName/Name")).filter(|n| !n.is_empty()).unwrap_or_else(|| text(p, "PartyLegalEntity/RegistrationName"));
            let a = at(p, "PostalAddress").map(|a| join([text(a, "StreetName"), join([text(a, "PostalZone"), text(a, "CityName")], " ")], ", ")).unwrap_or_default();
            (join([name, a], ", "), join(all(p, "PartyTaxScheme").map(|t| text(t, "CompanyID")), ", "))
        })
    };
    push(&mut s.head, "Datum", day(&text(root, "IssueDate")));
    if let Some((who, tax)) = party("AccountingSupplierParty") {
        push(&mut s.head, "Von", who);
        push(&mut s.head, "Steuernummer", tax);
    }
    if let Some((who, _)) = party("AccountingCustomerParty") {
        push(&mut s.head, "An", who);
    }
    push(&mut s.head, "Bestellung", text(root, "OrderReference/ID"));
    push(&mut s.head, "Geliefert", day(&text(root, "Delivery/ActualDeliveryDate")));
    push(&mut s.head, "Fällig", day(&text(root, "DueDate")));
    for p in all(root, "PaymentMeans") {
        push(&mut s.head, "Konto", text(p, "PayeeFinancialAccount/ID"));
    }
    for l in root.children().filter(|n| matches!(n.tag_name().name(), "InvoiceLine" | "CreditNoteLine")).take(MAX_LINES) {
        let count = at(l, "InvoicedQuantity").or(at(l, "CreditedQuantity"));
        s.lines.push([
            count.map(|q| join([number(&own(q), 0), unit(q.attribute("unitCode").unwrap_or("")).into()], "\u{a0}")).unwrap_or_default(),
            text(l, "Item/Name"),
            join([text(l, "Item/Description"), percent(&text(l, "Item/ClassifiedTaxCategory/Percent"))], " · "),
            amount(&text(l, "Price/PriceAmount"), &currency),
            amount(&text(l, "LineExtensionAmount"), &currency),
        ]);
    }
    let mut tax = String::new();
    for t in all(root, "TaxTotal") {
        for p in all(t, "TaxSubtotal") {
            s.taxes.push([percent(&text(p, "TaxCategory/Percent")), amount(&text(p, "TaxableAmount"), &currency), amount(&text(p, "TaxAmount"), &currency)]);
            push_note(&mut s.notes, text(p, "TaxCategory/TaxExemptionReason"));
        }
        if tax.is_empty() {
            tax = text(t, "TaxAmount");
        }
    }
    if let Some(m) = at(root, "LegalMonetaryTotal") {
        sum(&mut s.sums, "Zuschläge", &text(m, "ChargeTotalAmount"), &currency);
        sum(&mut s.sums, "Abzüge", &text(m, "AllowanceTotalAmount"), &currency);
        sum(&mut s.sums, "Netto", &text(m, "TaxExclusiveAmount"), &currency);
        sum(&mut s.sums, "Steuer", &tax, &currency);
        sum(&mut s.sums, "Brutto", &text(m, "TaxInclusiveAmount"), &currency);
        sum(&mut s.sums, "Angezahlt", &text(m, "PrepaidAmount"), &currency);
        sum(&mut s.sums, "Zu zahlen", &text(m, "PayableAmount"), &currency);
    }
    for n in all(root, "Note") {
        push_note(&mut s.notes, own(n));
    }
    push_note(&mut s.notes, text(root, "PaymentTerms/Note"));
    s
}

fn push_note(notes: &mut Vec<String>, n: String) {
    if !n.is_empty() && !notes.contains(&n) && notes.len() < 20 {
        notes.push(n);
    }
}

/// Zeros only where they say something.
fn sum(list: &mut Vec<(String, String)>, label: &str, value: &str, currency: &str) {
    let zero = value.bytes().all(|b| matches!(b, b'0' | b'.' | b'-'));
    if !value.is_empty() && (!zero || matches!(label, "Steuer" | "Zu zahlen")) {
        list.push((label.into(), amount(value, currency)));
    }
}

/// Some other XML: every value with the name of its element.
fn anything(root: Node) -> Shown {
    let mut s = Shown { title: root.tag_name().name().into(), ..Default::default() };
    for n in root.descendants().filter(|n| n.is_element() && !n.children().any(|c| c.is_element())).take(400) {
        push(&mut s.head, n.tag_name().name(), own(n));
    }
    s
}

/// On as many pages as it takes.
pub fn lay<'f>(fonts: &'f [Font; 2], s: &Shown, size: (f32, f32), side: f32, top: f32, bottom: f32) -> Flow<'f> {
    let mut f = Flow::new(fonts, size, side, top, bottom);
    f.heading(&s.title, Style::new(13.0).bold());
    f.y += 8.0;
    let (x, wide) = (f.left, f.right - f.left);
    pairs(&mut f, &s.head, x, wide);
    if !s.lines.is_empty() {
        f.y += 14.0;
        let cols = [left("Menge", 72.0), left("Leistung", wide - 242.0), right("Einzelpreis", 90.0), right("Netto", 80.0)];
        let mut t = Table::new(&cols, x);
        for [count, what, more, price, total] in &s.lines {
            t.row(&mut f, &[cell(count), cell(what).line(more, SMALL), cell(price), cell(total)], None, true, 0.0);
        }
    }
    if !s.taxes.is_empty() || !s.sums.is_empty() {
        f.y += 14.0;
        f.need((s.taxes.len().max(s.sums.len()) + 2) as f32 * Table::plain());
        let (page, start) = (f.pages.len(), f.y);
        if !s.taxes.is_empty() {
            let cols = [left("Steuersatz", 78.0), right("Netto", 90.0), right("Steuer", 72.0)];
            let mut t = Table::new(&cols, x);
            for [rate, net, tax] in &s.taxes {
                t.row(&mut f, &[cell(rate), cell(net), cell(tax)], None, true, 0.0);
            }
        }
        // next to it, if it is still the same page
        let end = f.y;
        if f.pages.len() == page {
            f.y = start;
        }
        let right_edge = f.right;
        for (label, value) in &s.sums {
            f.need(Table::plain());
            f.y += Table::plain() - 2.0;
            let (y, strong) = (f.y, if matches!(label.as_str(), "Brutto" | "Zu zahlen") { BODY.bold() } else { BODY });
            f.page().text(right_edge - 200.0, y, label, strong);
            f.page().text_right(right_edge, y, value, strong);
        }
        f.y = f.y.max(end);
    }
    if !s.notes.is_empty() {
        f.y += 14.0;
        s.notes.iter().for_each(|n| f.paragraph(n, SMALL));
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_lose_nothing() {
        for (s, least, t) in [("1234.5", 2, "1.234,50"), ("-0.005", 2, "−0,005"), ("2.0000", 0, "2"), ("1000000", 0, "1.000.000"), ("0", 2, "0,00"), ("1,5", 2, "1,5"), ("", 2, "")] {
            assert_eq!(number(s, least), t);
        }
        assert_eq!((day("20270115"), day("2027-01-15"), day("2027-01-15Z"), day("bald")), ("15.01.2027".into(), "15.01.2027".into(), "15.01.2027".into(), "bald".into()));
    }

    #[test]
    fn nonsense_does_no_harm() {
        let bomb = r#"<?xml version="1.0"?><!DOCTYPE l [<!ENTITY a "aaaaaaaaaa">]><Invoice>&a;</Invoice>"#;
        let deep = "<a>".repeat(200_000);
        for t in [bomb, &deep, "", "<a/>", "<a", "kein XML"] {
            assert_eq!(read(t.as_bytes()), None);
        }
        assert_eq!(read(b"<Order><Nr>7</Nr><Wer><Name>Anna</Name></Wer></Order>").unwrap().head, [("Nr".into(), "7".into()), ("Name".into(), "Anna".to_string())]);
    }
}
