//! The little Markdown an AI answers with. Links and pictures stay text: nothing in an answer leads out of the app.

use gpui_kit::SharedString;

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading(String),
    Text(String),
    /// How deep it is, its number if it has one, and the text.
    Item(usize, String, String),
    Table(Vec<Vec<String>>),
}

/// A piece of a line in one look.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Word(SharedString, bool),
    /// A receipt, by its id.
    Cite(String),
}

fn item(line: &str) -> Option<Block> {
    let t = line.trim_start();
    let depth = (line.len() - t.len()) / 2;
    if let Some(rest) = ["- ", "* ", "+ ", "• "].iter().find_map(|m| t.strip_prefix(m)) {
        return Some(Block::Item(depth.min(3), String::new(), rest.trim().into()));
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    let rest = t[digits..].strip_prefix(". ").or(t[digits..].strip_prefix(") "))?;
    (1..=2).contains(&digits).then(|| Block::Item(depth.min(3), format!("{}.", &t[..digits]), rest.trim().into()))
}

fn cells(line: &str) -> Vec<String> {
    line.trim().trim_matches('|').split('|').map(|c| c.trim().into()).collect()
}

fn divides(line: &str) -> bool {
    line.contains('-') && line.contains('|') && line.chars().all(|c| matches!(c, '-' | ':' | '|' | ' '))
}

pub fn blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("```")).collect();
    let mut out: Vec<Block> = vec![];
    // whether the next line goes on with the paragraph before
    let mut open = false;
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        i += 1;
        let t = l.trim();
        if t.is_empty() || t.len() > 2 && t.chars().all(|c| c == '-') {
            open = false;
        } else if t.starts_with('#') {
            out.push(Block::Heading(t.trim_start_matches('#').trim().into()));
            open = false;
        } else if t.contains('|') && lines.get(i).is_some_and(|n| divides(n)) {
            let mut rows = vec![cells(l)];
            i += 1;
            while let Some(n) = lines.get(i).filter(|n| n.contains('|')) {
                rows.push(cells(n));
                i += 1;
            }
            let wide = rows[0].len();
            rows.iter_mut().for_each(|r| r.resize(wide, String::new()));
            out.push(Block::Table(rows));
            open = false;
        } else if let Some(b) = item(l) {
            out.push(b);
            open = true;
        } else {
            match out.last_mut().filter(|_| open) {
                Some(Block::Text(x) | Block::Item(_, _, x)) => {
                    x.push(' ');
                    x.push_str(t);
                }
                _ => out.push(Block::Text(t.trim_start_matches("> ").into())),
            }
            open = true;
        }
    }
    out
}

/// What stands between two spaces belongs together and is not broken, such as a receipt with the full stop after it.
pub fn words(text: &str) -> Vec<Vec<Piece>> {
    let (mut out, mut now, mut word) = (vec![], vec![], String::new());
    let (mut bold, mut rest) = (false, text);
    fn close(word: &mut String, now: &mut Vec<Piece>, bold: bool) {
        if !word.is_empty() {
            now.push(Piece::Word(std::mem::take(word).into(), bold));
        }
    }
    while let Some(c) = rest.chars().next() {
        if let Some(r) = rest.strip_prefix("**") {
            close(&mut word, &mut now, bold);
            (bold, rest) = (!bold, r);
        } else if let Some((id, r)) = rest.strip_prefix("[[").and_then(|r| r.split_once("]]")) {
            close(&mut word, &mut now, bold);
            now.push(Piece::Cite(id.into()));
            rest = r;
        } else {
            rest = &rest[c.len_utf8()..];
            match c {
                // an amount is not torn from its sign
                '\u{a0}' => word.push(c),
                c if c.is_whitespace() => {
                    close(&mut word, &mut now, bold);
                    if !now.is_empty() {
                        out.push(std::mem::take(&mut now));
                    }
                }
                '`' => {}
                c => word.push(c),
            }
        }
    }
    close(&mut word, &mut now, bold);
    if !now.is_empty() {
        out.push(now);
    }
    out
}

/// For the clipboard: without marks, and receipts by their names.
pub fn plain(text: &str, name: impl Fn(&str) -> Option<String>) -> String {
    let line = |t: &str| {
        let words = words(t).into_iter().map(|w| w.into_iter().filter_map(|p| match p {
            Piece::Word(w, _) => Some(w.to_string()),
            Piece::Cite(id) => name(&id).map(|n| format!("({n})")),
        }).collect::<String>());
        words.filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
    };
    let all = blocks(text).into_iter().map(|b| match b {
        Block::Heading(t) | Block::Text(t) => line(&t),
        Block::Item(d, n, t) => format!("{}{} {}", "  ".repeat(d), if n.is_empty() { "-" } else { &n }, line(&t)),
        Block::Table(rows) => rows.iter().map(|r| r.iter().map(|c| line(c)).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n"),
    });
    all.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_told_apart() {
        let b = blocks("### Offen\nEins\nzwei\n\n- a\n  - b\n  weiter\n2. c\n\n| A | B |\n|---|---|\n| 1 |\n\n---\n2027 war gut");
        assert_eq!(b, [
            Block::Heading("Offen".into()),
            Block::Text("Eins zwei".into()),
            Block::Item(0, String::new(), "a".into()),
            Block::Item(1, String::new(), "b weiter".into()),
            Block::Item(0, "2.".into(), "c".into()),
            Block::Table(vec![vec!["A".into(), "B".into()], vec!["1".into(), String::new()]]),
            Block::Text("2027 war gut".into()),
        ]);
    }

    #[test]
    fn a_receipt_keeps_the_full_stop_after_it() {
        let w = words("**Sehr gut** [[x1]]. 20,00\u{a0}€ [[offen");
        let word = |t: &str, b| Piece::Word(t.to_string().into(), b);
        assert_eq!(w, [vec![word("Sehr", true)], vec![word("gut", true)], vec![Piece::Cite("x1".into()), word(".", false)], vec![word("20,00\u{a0}€", false)], vec![word("[[offen", false)]]);
        assert_eq!(plain("- **Taxi** [[x1]], [[weg]]", |id| (id == "x1").then(|| "Bahnhof".into())), "- Taxi (Bahnhof),");
    }
}
