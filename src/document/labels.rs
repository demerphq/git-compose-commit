//! Item labels in plain text: "a)", "(b)", "iv." or "(2)", read as a
//! position in their sequence and written back for any position.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Counter {
    Lower,
    Upper,
    LowerRoman,
    UpperRoman,
    Digits,
}

/// How a list writes its labels: the counter, and the punctuation round it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LabelStyle {
    counter: Counter,
    open: bool,
    close: char,
}

const ROMAN: [(usize, &str); 13] = [
    (1000, "m"),
    (900, "cm"),
    (500, "d"),
    (400, "cd"),
    (100, "c"),
    (90, "xc"),
    (50, "l"),
    (40, "xl"),
    (10, "x"),
    (9, "ix"),
    (5, "v"),
    (4, "iv"),
    (1, "i"),
];

fn to_roman(mut n: usize) -> String {
    let mut out = String::new();
    for (value, digits) in ROMAN {
        while n >= value {
            out.push_str(digits);
            n -= value;
        }
    }
    out
}

fn from_roman(text: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    (1..=3999).find(|&n| to_roman(n) == lower)
}

/// Whether a list's bare labels read as roman numerals. "i", "v" and "x"
/// alone are letters too: they count as roman in a list that starts at "i",
/// or one whose labels are all numerals and include a longer one such as
/// "iv". One odd "(iv)" in a list of a), b), c) leaves it lettered.
pub(crate) fn roman_list(labels: &[&str]) -> bool {
    let bare = |label: &&str| label.trim_matches(['(', ')', '.']).to_owned();
    let first = labels.first().map(bare).unwrap_or_default();
    first.eq_ignore_ascii_case("i")
        || (labels
            .iter()
            .all(|label| from_roman(&bare(label)).is_some())
            && labels.iter().any(|label| bare(label).len() > 1))
}

impl LabelStyle {
    /// Read a marker such as "(iv)" as its style and position, counting
    /// letters as roman numerals when `roman` is set.
    pub(crate) fn parse(marker: &str, roman: bool) -> Option<(Self, usize)> {
        let open = marker.starts_with('(');
        let close = marker.chars().last()?;
        if !matches!(close, ')' | '.') {
            return None;
        }
        let label = &marker[usize::from(open)..marker.len() - 1];
        let upper = label.chars().all(|ch| ch.is_ascii_uppercase());
        let (counter, n) = if label.chars().all(|ch| ch.is_ascii_digit()) {
            (Counter::Digits, label.parse().ok()?)
        } else if roman || label.len() > 1 {
            let counter = if upper {
                Counter::UpperRoman
            } else {
                Counter::LowerRoman
            };
            (counter, from_roman(label)?)
        } else {
            let ch = label.chars().next()?;
            let counter = if upper {
                Counter::Upper
            } else {
                Counter::Lower
            };
            (counter, (ch.to_ascii_lowercase() as u8 - b'a') as usize + 1)
        };
        Some((
            Self {
                counter,
                open,
                close,
            },
            n,
        ))
    }

    /// The marker for position `n`, or None past "z".
    pub(crate) fn render(self, n: usize) -> Option<String> {
        let label = match self.counter {
            Counter::Digits => n.to_string(),
            Counter::Lower | Counter::Upper => {
                if !(1..=26).contains(&n) {
                    return None;
                }
                let ch = char::from(b'a' + (n - 1) as u8);
                if self.counter == Counter::Upper {
                    ch.to_ascii_uppercase().to_string()
                } else {
                    ch.to_string()
                }
            }
            Counter::LowerRoman => to_roman(n),
            Counter::UpperRoman => to_roman(n).to_ascii_uppercase(),
        };
        let open = if self.open { "(" } else { "" };
        Some(format!("{open}{label}{}", self.close))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_read_and_write_their_sequence() {
        let (style, n) = LabelStyle::parse("(iv)", true).unwrap();
        assert_eq!(n, 4);
        assert_eq!(style.render(5).as_deref(), Some("(v)"));
        let (style, n) = LabelStyle::parse("b)", false).unwrap();
        assert_eq!(n, 2);
        assert_eq!(style.render(3).as_deref(), Some("c)"));
        assert_eq!(style.render(27), None);
        let (style, n) = LabelStyle::parse("(9)", false).unwrap();
        assert_eq!((n, style.render(10).as_deref()), (9, Some("(10)")));
        let (style, _) = LabelStyle::parse("C.", false).unwrap();
        assert_eq!(style.render(4).as_deref(), Some("D."));
        assert!(roman_list(&["i)", "ii)"]));
        assert!(!roman_list(&["h)", "i)"]));
        assert!(roman_list(&["(iv)", "(v)", "(vi)"]));
        assert!(!roman_list(&["a)", "b)", "(iv)", "c)"]));
    }
}
