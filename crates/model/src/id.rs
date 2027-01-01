//! Names of things. Devices make them up themselves, because a receipt is there before the server knows about it.

use sha2::{Digest, Sha256};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Crockford's base32: no I, L, O or U, so it can be read out and typed.
pub fn to_text(bytes: &[u8]) -> String {
    let (mut buf, mut bits, mut out) = (0u32, 0, String::new());
    for b in bytes {
        buf = (buf << 8) | *b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[(buf >> bits) as usize & 31] as char);
        }
        buf &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(ALPHABET[(buf << (5 - bits)) as usize & 31] as char);
    }
    out
}

/// The bytes of a base32 text; spaces and dashes are ignored, look-alikes accepted.
pub fn from_text(text: &str) -> Option<Vec<u8>> {
    let (mut buf, mut bits, mut out) = (0u32, 0, vec![]);
    for c in text.chars().filter(|c| !c.is_whitespace() && *c != '-') {
        let c = match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        let v = ALPHABET.iter().position(|a| *a as char == c)? as u32;
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    (buf == 0).then_some(out)
}

/// 26 characters nobody can guess and no two devices make up twice.
pub fn new_id() -> String {
    let mut b = [0; 16];
    getrandom::fill(&mut b).expect("the system has no randomness");
    to_text(&b)
}

/// Whether a text from outside can be one of [`new_id`].
pub fn is_id(text: &str) -> bool {
    text.len() == 26 && text.bytes().all(|b| ALPHABET.contains(&b))
}

/// The name of an original: its SHA-256 in hex. The same file has the same name everywhere.
pub fn file_id(content: &[u8]) -> String {
    Sha256::digest(content).iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether a text from outside can be one of [`file_id`]. It becomes the name of a file on disk.
pub fn is_file_id(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let (a, b) = (new_id(), new_id());
        assert!(a != b && is_id(&a) && !is_id(&a[1..]) && !is_id("../../etc/passwd/0000000000"));
        assert_eq!(from_text(&to_text(&[1, 2, 3, 250])).unwrap(), [1, 2, 3, 250]);
        assert_eq!(file_id(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(is_file_id(&file_id(b"")) && !is_file_id("../x") && !is_file_id(&"G".repeat(64)));
    }
}
