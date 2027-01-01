//! The core of the iPhone app: [`groschen_client`] in the form Swift can call. Nothing is decided here; amounts and
//! dates are written the way all Groschen apps write them.

uniffi::setup_scaffolding!();

mod core;
mod edit;
mod view;

pub use crate::core::{CodeInfo, Core, CoreError, DeviceInfo, HistoryLine, NewFile, Observer, PairingCode, Secrets};
pub use edit::{FieldText, TaxEntry, format_amount, split_tax};
pub use view::{Choice, Choices, FailureInfo, Field, FieldInfo, FileInfo, HintInfo, Home, Month, Overview, Payment, Query, ReceiptInfo, ReceiptRow, Source, Standing, Status, TaxInfo, Total};
