//! One page with text and lines. Measured from the top left, in points.

use super::file::num;
use super::font::Font;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub size: f32,
    pub bold: bool,
    /// 0 = black
    pub gray: f32,
}

pub const INK: f32 = 0.1;
pub const SOFT: f32 = 0.42;

impl Style {
    pub const fn new(size: f32) -> Self {
        Self { size, bold: false, gray: INK }
    }

    pub const fn bold(self) -> Self {
        Self { bold: true, ..self }
    }

    pub const fn soft(self) -> Self {
        Self { gray: SOFT, ..self }
    }
}

pub struct Canvas<'f> {
    pub w: f32,
    pub h: f32,
    pub content: String,
    /// Areas that lead to the pages of a receipt: left, top, right, bottom, number.
    pub links: Vec<([f32; 4], usize)>,
    fonts: &'f [Font; 2],
}

impl<'f> Canvas<'f> {
    pub fn new(fonts: &'f [Font; 2], w: f32, h: f32) -> Self {
        Self { w, h, content: String::new(), links: vec![], fonts }
    }

    pub fn width(&self, text: &str, s: Style) -> f32 {
        width(self.fonts, text, s)
    }

    /// `y` is the line the letters stand on.
    pub fn text(&mut self, x: f32, y: f32, text: &str, s: Style) {
        if !text.is_empty() {
            let shown = self.fonts[s.bold as usize].show(text);
            self.content.push_str(&format!("{} g BT/F{} {} Tf {} {} Td {shown}TJ ET\n", num(s.gray), s.bold as u8, num(s.size), num(x), num(self.h - y)));
        }
    }

    pub fn text_right(&mut self, x: f32, y: f32, text: &str, s: Style) {
        self.text(x - self.width(text, s), y, text, s);
    }

    pub fn line(&mut self, x1: f32, x2: f32, y: f32, width: f32, gray: f32) {
        self.content.push_str(&format!("{} G {} w {} {} m {} {} l S\n", num(gray), num(width), num(x1), num(self.h - y), num(x2), num(self.h - y)));
    }
}

pub fn width(fonts: &[Font; 2], text: &str, s: Style) -> f32 {
    fonts[s.bold as usize].width(text) * s.size
}

/// Breaks at spaces and after hyphens; a word that is too long for a line wherever it has to. What does not fit into
/// `most` lines ends with an ellipsis.
pub fn wrap(fonts: &[Font; 2], text: &str, s: Style, room: f32, most: usize) -> Vec<String> {
    let fits = |t: &str| width(fonts, t, s) <= room;
    let mut lines: Vec<String> = vec![];
    // no letter is narrower than a tenth of the size: more than this is never seen
    let most_letters = (room / s.size * 10.0) as usize * (most + 1) + 1;
    let text = text.char_indices().nth(most_letters).map_or(text, |(i, _)| &text[..i]);
    for paragraph in text.lines() {
        let mut line = String::new();
        for piece in pieces(paragraph) {
            let longer = format!("{line}{piece}");
            if fits(longer.trim_end()) {
                line = longer;
                continue;
            }
            if !line.trim().is_empty() {
                lines.push(line.trim_end().into());
            }
            line = piece.trim_start().into();
            while !fits(line.trim_end()) {
                let at = cut(fonts, &line, s, room);
                let rest = line.split_off(at);
                lines.push(std::mem::replace(&mut line, rest));
                // text like this is nonsense, and there may be a lot of it
                if lines.len() > most {
                    break;
                }
            }
            if lines.len() > most {
                break;
            }
        }
        if !line.trim().is_empty() {
            lines.push(line.trim_end().into());
        }
        if lines.len() > most {
            break;
        }
    }
    if lines.len() > most {
        lines.truncate(most);
        if let Some(l) = lines.last_mut() {
            while !l.is_empty() && !fits(&format!("{l}…")) {
                l.pop();
            }
            *l = format!("{}…", l.trim_end());
        }
    }
    lines
}

/// Where a word that is too long ends on this line. At least one letter stays, or there would be no end.
fn cut(fonts: &[Font; 2], word: &str, s: Style, room: f32) -> usize {
    let (mut sum, mut at) = (0.0, 0);
    for (i, c) in word.char_indices() {
        sum += width(fonts, c.encode_utf8(&mut [0; 4]), s);
        if sum > room && i > 0 {
            break;
        }
        at = i + c.len_utf8();
    }
    // together the letters may be a little wider than one by one
    while width(fonts, &word[..at], s) > room
        && let Some((i, _)) = word[..at].char_indices().next_back().filter(|(i, _)| *i > 0)
    {
        at = i;
    }
    at
}

/// "Messe-Aufbau heute" → "Messe-", "Aufbau ", "heute". A space that must not break does not.
fn pieces(text: &str) -> Vec<&str> {
    let (mut out, mut from) = (vec![], 0);
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (i, (at, c)) in chars.iter().enumerate() {
        let next = chars.get(i + 1).map(|(_, c)| *c);
        let space = *c == ' ' && next != Some(' ');
        let hyphen = matches!(c, '-' | '/') && i > 0 && chars[i - 1].1.is_alphabetic() && next.is_some_and(char::is_alphabetic);
        if space || hyphen {
            out.push(&text[from..at + c.len_utf8()]);
            from = at + c.len_utf8();
        }
    }
    out.push(&text[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_break_where_they_may() {
        let f = Font::both();
        let s = Style::new(10.0);
        assert_eq!(wrap(&f, "Messe-Aufbau am Morgen", s, 62.0, 9), ["Messe-", "Aufbau am", "Morgen"]);
        assert_eq!(wrap(&f, "eins zwei drei vier", s, 50.0, 2), ["eins zwei", "drei vier"]);
        assert_eq!(wrap(&f, "eins zwei drei vier fünf", s, 50.0, 2), ["eins zwei", "drei vier…"]);
        assert_eq!(wrap(&f, "", s, 50.0, 2), Vec::<String>::new());
        for t in ["Donaudampfschifffahrtsgesellschaft", &"x".repeat(100_000), "\u{a0}\u{a0}", "🧾🧾🧾 Ä"] {
            for l in wrap(&f, t, s, 50.0, 3) {
                assert!(width(&f, &l, s) <= 50.0, "{l}");
            }
        }
    }
}
