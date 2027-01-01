//! The code a new device reads: as a QR code, as a link or as text.

use crate::net::{Address, Reach};
use groschen_model::id::{from_text, to_text};
use iroh::EndpointId;
use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;
use sha2::{Digest, Sha256};

const PREFIX: &str = "GR1-";

#[derive(Debug, Clone, PartialEq)]
pub struct Ticket {
    pub server: Address,
    pub code: String,
    /// The company's code, which everybody may have: an admin still has to let the person in. Otherwise it is from a
    /// person's own device, works once and only for a short time.
    pub company: bool,
}

/// Without field names and with raw bytes: every character makes the QR code finer and harder to read.
#[derive(Serialize, Deserialize)]
struct Wire(ByteBuf, Reach, Option<String>, Vec<String>, String, bool);

fn sum(b: &[u8]) -> [u8; 3] {
    let h = Sha256::digest(b);
    [h[0], h[1], h[2]]
}

impl Ticket {
    pub fn to_text(&self) -> String {
        let s = &self.server;
        let id = s.id.parse::<EndpointId>().map(|i| i.as_bytes().to_vec()).unwrap_or_default();
        // the address inside one's own network saves the detour; two are enough for that
        let addrs = s.addrs.iter().take(2).cloned().collect();
        let mut b = vec![];
        ciborium::into_writer(&Wire(ByteBuf::from(id), s.reach, s.relay.clone(), addrs, self.code.clone(), self.company), &mut b).expect("writing to memory");
        b.extend(sum(&b));
        format!("{PREFIX}{}", to_text(&b))
    }

    /// Opens the app where it is installed.
    pub fn to_link(&self) -> String {
        format!("groschen:{}", self.to_text())
    }

    /// Finds the code in a pasted text or link; None when it is incomplete or something else.
    pub fn parse(text: &str) -> Option<Self> {
        let start = text.to_ascii_uppercase().find(PREFIX)? + PREFIX.len();
        let rest = text.get(start..)?;
        // an e-mail may have broken it into lines, but the sentence after it does not belong to it
        let b = from_text(rest).or_else(|| from_text(rest.split_whitespace().next()?))?;
        let (body, s) = b.split_at_checked(b.len().checked_sub(3)?)?;
        if s != sum(body) {
            return None;
        }
        let Wire(id, reach, relay, addrs, code, company) = ciborium::from_reader(body).ok()?;
        let id = EndpointId::from_bytes(id.as_slice().try_into().ok()?).ok()?;
        Some(Self { server: Address { id: id.to_string(), reach, relay, addrs }, code, company })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::device_id;

    #[test]
    fn code_survives_copying_but_not_typos() {
        let t = Ticket { server: Address { id: device_id(&[7; 32]), reach: Reach::Public, relay: Some("https://relay.example/".into()), addrs: vec!["192.0.2.4:4242".into()] }, code: "ABCDEF".into(), company: true };
        let text = t.to_text();
        assert!(text.len() < 200, "{}", text.len());
        assert_eq!(Ticket::parse(&format!("  {}\n", text.to_lowercase())).unwrap(), t);
        assert_eq!(Ticket::parse(&t.to_link()).unwrap(), t);
        assert_eq!(Ticket::parse(&format!("Dein Code: {text} Viele Grüße")).unwrap(), t);
        assert_eq!(Ticket::parse(&format!("{}\n{}", &text[..60], &text[60..])).unwrap(), t);
        let broken = text[..text.len() - 9].to_string() + "0" + &text[text.len() - 8..];
        assert!(broken == text || Ticket::parse(&broken).is_none());
        for bad in [&text[..text.len() - 4], "GR1-", "hallo", "", "ß GR1-"] {
            assert!(Ticket::parse(bad).is_none());
        }
    }
}
