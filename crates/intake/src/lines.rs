//! Recognised words put back into the lines they are read in, so that an amount stays next to its label.

/// A piece of text and where it stands, from the top left, in any unit.
#[derive(Debug, Clone)]
pub struct Word {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub fn text(mut words: Vec<Word>) -> String {
    words.retain(|w| !w.text.trim().is_empty() && w.h > 0.);
    words.sort_by(|a, b| (a.y + a.h / 2.).total_cmp(&(b.y + b.h / 2.)));
    let mut lines: Vec<Vec<Word>> = vec![];
    for w in words {
        let middle = w.y + w.h / 2.;
        // receipts are photographed a little askew: compared with the last word of the line, not the first
        let fits = lines.last().and_then(|l| l.iter().min_by(|a, b| gap(a, &w).total_cmp(&gap(b, &w)))).is_some_and(|n| (n.y + n.h / 2. - middle).abs() < n.h.max(w.h) * 0.5);
        match lines.last_mut() {
            Some(l) if fits => l.push(w),
            _ => lines.push(vec![w]),
        }
    }
    let mut out = String::new();
    for mut l in lines {
        l.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut end = f64::MAX;
        for w in &l {
            if w.x - end > w.h * 1.2 {
                out.push_str("  ");
            } else if end != f64::MAX {
                out.push(' ');
            }
            out.push_str(w.text.trim());
            end = w.x + w.w;
        }
        out.push('\n');
    }
    out
}

fn gap(a: &Word, b: &Word) -> f64 {
    (b.x - (a.x + a.w)).max(a.x - (b.x + b.w)).max(0.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_stay_beside_their_labels() {
        let w = |t: &str, x: f64, y: f64| Word { text: t.into(), x, y, w: t.len() as f64 * 8., h: 14. };
        // the right side hangs a little lower, and the order is that of the columns
        let t = text(vec![w("Summe", 10., 100.), w("Netto", 10., 120.), w("12,00", 200., 104.), w("10,08", 200., 124.), w("EUR", 245., 104.), w(" ", 0., 0.)]);
        assert_eq!(t, "Summe  12,00 EUR\nNetto  10,08\n");
    }
}
