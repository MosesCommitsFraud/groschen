//! From what somebody typed or picked to a change.

use crate::core::{CoreError, message};
use crate::view::Field;
use chrono::NaiveDate;
use groschen_client::model::{Change, Payment, Tax, format};

/// Amounts as typed, dates as "2027-01-13", choices by their id.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FieldText {
    pub field: Field,
    pub text: String,
}

/// One line of the taxes, amounts as typed.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TaxEntry {
    /// 1900 = 19 %
    pub rate: u32,
    pub net: String,
    pub tax: String,
}

fn amount(text: &str, currency: &str) -> Result<Option<i64>, CoreError> {
    match text.trim() {
        "" => Ok(None),
        t => format::parse_amount(t, currency).map(Some).ok_or_else(|| message(&format!("„{t}“ ist kein Betrag."))),
    }
}

/// `currency`: of the receipt before the changes.
pub fn changes(values: Vec<FieldText>, currency: &str) -> Result<Vec<Change>, CoreError> {
    // how many digits an amount has depends on a currency that changes with it
    let currency = values.iter().find(|v| v.field == Field::Currency).map_or(currency, |v| v.text.trim()).to_ascii_uppercase();
    values
        .iter()
        .map(|v| {
            let t = v.text.clone();
            Ok(match v.field {
                Field::What => Change::What(t),
                Field::Occasion => Change::Occasion(t),
                Field::Guests => Change::Guests(t),
                Field::Merchant => Change::Merchant(t),
                Field::Number => Change::Number(t),
                Field::Date if t.is_empty() => Change::Date(None),
                Field::Date => Change::Date(Some(NaiveDate::parse_from_str(&t, "%Y-%m-%d").map_err(|_| message("Dieses Datum gibt es nicht."))?)),
                Field::Gross => Change::Gross(amount(&t, &currency)?),
                Field::Tip => Change::Tip(amount(&t, &currency)?),
                Field::Euro => Change::Euro(amount(&t, "EUR")?),
                Field::Currency => Change::Currency(t),
                Field::Payment => Change::Payment(payment(&t)),
                Field::Category => Change::Category(t),
                Field::Trip => Change::Trip(t),
                Field::Project => Change::Project(t),
                Field::CostCenter => Change::CostCenter(t),
                Field::Taxes | Field::Person => return Err(message("Dieses Feld lässt sich so nicht ändern.")),
            })
        })
        .collect()
}

const PAYMENTS: [(Payment, &str); 5] = [(Payment::Unknown, ""), (Payment::Cash, "cash"), (Payment::Private, "private"), (Payment::CompanyCard, "company-card"), (Payment::Invoice, "invoice")];

fn payment(id: &str) -> Payment {
    PAYMENTS.iter().find(|(_, i)| *i == id).map_or(Payment::Unknown, |(p, _)| *p)
}

pub fn payment_id(p: Payment) -> &'static str {
    PAYMENTS.iter().find(|(x, _)| *x == p).map_or("", |(_, i)| i)
}

pub fn taxes(entries: Vec<TaxEntry>, currency: &str) -> Result<Change, CoreError> {
    let t = entries.iter().map(|e| Ok(Tax { rate: e.rate, net: amount(&e.net, currency)?.unwrap_or(0), tax: amount(&e.tax, currency)?.unwrap_or(0) }));
    Ok(Change::Taxes(t.collect::<Result<_, CoreError>>()?))
}

/// Splits an amount that includes the tax. None when it is not an amount.
#[uniffi::export]
pub fn split_tax(rate: u32, gross: &str, currency: &str) -> Option<TaxEntry> {
    let t = Tax::from_gross(rate, format::parse_amount(gross, currency)?);
    Some(TaxEntry { rate, net: format::amount(t.net, currency), tax: format::amount(t.tax, currency) })
}

/// Writes an amount the way the app does: "12,5" → "12,50 €". None when it is not one.
#[uniffi::export]
pub fn format_amount(text: &str, currency: &str) -> Option<String> {
    format::parse_amount(text, currency).map(|v| format::money(v, currency))
}
