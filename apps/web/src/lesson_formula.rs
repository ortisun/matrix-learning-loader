//! Typesets a ```` ```formula ```` fence as MathML. One line of the fence is one
//! line of the derivation. The notation stays readable in the source:
//!
//! - `{a}/{b}` stacks a fraction; a plain `/` stays on the line;
//! - `x^2`, `x^{t+1}` and `x_{t}` raise and lower the next item or group;
//! - `sum_{t=1}^{n}` and `prod_{…}^{…}` put their limits above and below;
//! - `sqrt{…}` draws the root; `"any words"` stay upright, as do names of two
//!   or more letters; a single letter is a variable, and `40 "ms"` keeps a
//!   space before the unit;
//! - `&` lines the rows up, usually written `&=`;
//! - `@new{…}`, `@bad{…}` and `@old{…}` colour a part as the figures do.
//!
//! Anything unbalanced returns `None`, and the fence shows as code.

use crate::lesson_simulation::escape;

struct Reader {
    chars: Vec<char>,
    at: usize,
    depth: usize,
}

const BIG: [(&str, &str); 2] = [("sum", "∑"), ("prod", "∏")];
const TONES: [&str; 3] = ["new", "bad", "old"];

impl Reader {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn take(&mut self, wanted: char) -> bool {
        let found = self.peek() == Some(wanted);
        self.at += usize::from(found);
        found
    }

    fn take_while(&mut self, keep: impl Fn(char) -> bool) -> String {
        let start = self.at;
        while self.peek().is_some_and(&keep) {
            self.at += 1;
        }
        self.chars[start..self.at].iter().collect()
    }

    /// The content of `{…}`, the opening brace already read.
    fn group(&mut self) -> Option<String> {
        self.depth += 1;
        if self.depth > 12 {
            return None;
        }
        let inner = self.row()?;
        self.depth -= 1;
        self.take('}').then(|| format!("<mrow>{inner}</mrow>"))
    }

    /// Items up to a closing bracket, a column mark or the end.
    fn row(&mut self) -> Option<String> {
        let mut out = String::new();
        // A minus or plus with nothing before it, or right after a sign, is a sign
        // itself: it sits close to its number.
        let mut leading = true;
        let mut after_words = false;
        loop {
            let spaced = !self.take_while(|c| c == ' ').is_empty();
            match self.peek() {
                None | Some('}' | ')' | ']' | '&') => return Some(out),
                Some(sign @ ('-' | '−' | '+')) if leading => {
                    self.at += 1;
                    leading = false;
                    after_words = false;
                    let sign = if sign == '+' { '+' } else { '−' };
                    out.push_str(&format!("<mo form=\"prefix\">{sign}</mo>"));
                }
                Some(next) => {
                    // A unit keeps its distance from the number, and a number
                    // from the word before it: 40 ms, mod 23.
                    let word = self.chars.get(self.at + 1).is_some_and(|c| *c != ' ');
                    let unit = next == '"' && word && !leading;
                    if spaced && (unit || after_words && next.is_alphanumeric()) {
                        out.push_str("<mspace width=\"0.25em\"></mspace>");
                    }
                    after_words = next == '"';
                    let item = self.scripted()?;
                    leading = item.starts_with("<mo>");
                    out.push_str(&item);
                }
            }
        }
    }

    /// One item with its fraction bar, limits, subscript and superscript.
    fn scripted(&mut self) -> Option<String> {
        let grouped = self.peek() == Some('{');
        let (base, big) = self.item()?;
        if grouped && self.peek() == Some('/') && self.chars.get(self.at + 1) == Some(&'{') {
            self.at += 2;
            let below = self.group()?;
            let fraction = format!("<mfrac>{base}{below}</mfrac>");
            return self.scripts(fraction, false);
        }
        self.scripts(base, big)
    }

    fn scripts(&mut self, base: String, big: bool) -> Option<String> {
        let (mut low, mut high) = (None, None);
        loop {
            let slot = match self.peek() {
                Some('_') if low.is_none() => &mut low,
                Some('^') if high.is_none() => &mut high,
                Some('_' | '^') => return None,
                _ => break,
            };
            self.at += 1;
            let sign = if self.take('−') { "<mo>−</mo>" } else { "" };
            *slot = Some(format!("<mrow>{sign}{}</mrow>", self.item()?.0));
        }
        let (both, under, over) = if big {
            ("munderover", "munder", "mover")
        } else {
            ("msubsup", "msub", "msup")
        };
        Some(match (low, high) {
            (Some(low), Some(high)) => format!("<{both}>{base}{low}{high}</{both}>"),
            (Some(low), None) => format!("<{under}>{base}{low}</{under}>"),
            (None, Some(high)) => format!("<{over}>{base}{high}</{over}>"),
            (None, None) => base,
        })
    }

    /// A single item, and whether it is a big operator that carries limits.
    fn item(&mut self) -> Option<(String, bool)> {
        let first = self.peek()?;
        if first.is_ascii_digit() {
            let mut number = self.take_while(|c| c.is_ascii_digit() || ".,".contains(c));
            while number.ends_with(['.', ',']) {
                number.pop();
                self.at -= 1;
            }
            return Some((format!("<mn>{number}</mn>"), false));
        }
        if first.is_alphabetic() && !"∑∏".contains(first) {
            let word = self.take_while(char::is_alphabetic);
            if let Some((_, sign)) = BIG.iter().find(|(name, _)| *name == word) {
                return Some((format!("<mo movablelimits=\"false\">{sign}</mo>"), true));
            }
            if word == "sqrt" && self.take('{') {
                return Some((format!("<msqrt>{}</msqrt>", self.group()?), false));
            }
            let item = if word.chars().count() == 1 {
                format!("<mi>{}</mi>", escape(&word))
            } else {
                words(&word)
            };
            return Some((item, false));
        }
        self.at += 1;
        let item = match first {
            '{' => self.group()?,
            '"' => {
                let text = self.take_while(|c| c != '"');
                if !self.take('"') {
                    return None;
                }
                words(&text)
            }
            '@' => {
                let tone = self.take_while(char::is_alphabetic);
                if !TONES.contains(&tone.as_str()) || !self.take('{') {
                    return None;
                }
                format!("<mrow class=\"tone-{tone}\">{}</mrow>", self.group()?)
            }
            // The pair is one item, so both sides grow together and a power
            // applies to the whole. `(0, 5]` is a valid interval.
            '(' | '[' => {
                self.depth += 1;
                if self.depth > 12 {
                    return None;
                }
                let inner = self.row()?;
                self.depth -= 1;
                let close = self.peek().filter(|c| matches!(c, ')' | ']'))?;
                self.at += 1;
                format!("<mrow><mo>{first}</mo>{inner}<mo>{close}</mo></mrow>")
            }
            '|' => "<mo stretchy=\"false\">|</mo>".to_owned(),
            '‖' => "<mo stretchy=\"false\">‖</mo>".to_owned(),
            '%' | '$' => format!("<mtext>{first}</mtext>"),
            '-' => "<mo>−</mo>".to_owned(),
            '^' | '_' => return None,
            other => format!("<mo>{}</mo>", escape(&other.to_string())),
        };
        Some((item, false))
    }
}

/// The formula as one MathML element, or `None` when the notation is broken.
pub(crate) fn mathml(source: &str) -> Option<String> {
    let mut rows = Vec::new();
    for line in source.lines().filter(|line| !line.trim().is_empty()) {
        let mut reader = Reader {
            chars: line.trim().chars().collect(),
            at: 0,
            depth: 0,
        };
        let mut cells = Vec::new();
        loop {
            cells.push(format!(
                "<mtd><mstyle displaystyle=\"true\">{}</mstyle></mtd>",
                reader.row()?
            ));
            if !reader.take('&') {
                break;
            }
        }
        if reader.peek().is_some() {
            return None;
        }
        rows.push(format!("<mtr>{}</mtr>", cells.concat()));
    }
    (1..=24).contains(&rows.len()).then(|| {
        format!(
            "<math display=\"block\"><mtable>{}</mtable></math>",
            rows.concat()
        )
    })
}

/// Words inside a formula. `mtext` counts as space in MathML, and an operator
/// between spaces loses its margins, so words are identifiers. Plain spaces at
/// the edges would be trimmed.
fn words(text: &str) -> String {
    let text = escape(text).replace(' ', "\u{a0}");
    format!("<mi class=\"words\" mathvariant=\"normal\">{text}</mi>")
}

#[cfg(test)]
mod tests {
    use super::mathml;

    #[test]
    fn a_derivation_is_typeset_line_by_line() {
        let html = mathml("P &= sum_{t=1}^{n} {F_t}/{(1+y)^t}\n&= 190,91").unwrap();
        assert_eq!(html.matches("<mtr>").count(), 2);
        assert!(html.contains("<munderover><mo movablelimits=\"false\">∑</mo>"));
        assert!(
            html.contains("<mfrac><mrow><msub><mi>F</mi><mrow><mi>t</mi></mrow></msub></mrow>")
        );
        assert!(html.contains("<mn>190,91</mn>"));
        assert!(html.contains("<mo>)</mo></mrow><mrow><mi>t</mi></mrow></msup>"));
    }

    #[test]
    fn words_stay_upright_colours_follow_the_figures_and_text_is_escaped() {
        let html = mathml("@new{Dmod} = {\"preço < 1\"}/{1 + y}, 10/2").unwrap();
        assert!(
            html.contains("class=\"tone-new\"")
                && html.contains("<mi class=\"words\" mathvariant=\"normal\">Dmod</mi>")
        );
        assert!(html.contains("preço\u{a0}&lt;\u{a0}1"));
        assert!(html.contains("<mn>10</mn><mo>/</mo><mn>2</mn>"));
    }

    #[test]
    fn a_negative_number_keeps_its_sign_close() {
        let sign = "<mo form=\"prefix\">−</mo><mn>5</mn>";
        for source in ["(−5)", "x = -5", "3 × −5"] {
            assert!(mathml(source).unwrap().contains(sign), "{source}");
        }
        assert!(mathml("3 − 5").unwrap().contains("<mo>−</mo>"));
        assert!(
            mathml("x = +25")
                .unwrap()
                .contains("<mo form=\"prefix\">+</mo>")
        );
        assert!(mathml("2 + 5").unwrap().contains("<mo>+</mo>"));
    }

    #[test]
    fn words_are_not_space_so_the_operator_between_them_keeps_its_margins() {
        for source in [
            "\"loss\" + \"write-off\" &= 9",
            "\"PN\" &= @bad{\"no offer\"}",
        ] {
            assert!(!mathml(source).unwrap().contains("<mtext>"), "{source}");
        }
    }

    #[test]
    fn a_unit_keeps_a_space_from_its_number() {
        let space = "<mspace width=\"0.25em\"></mspace><mi class=\"words\"";
        for source in ["40 \"ms\"", "{1000 \"ms\"}/{25}", "10^6 \"bits/s\""] {
            assert!(mathml(source).unwrap().contains(space), "{source}");
        }
        let after = ">mod</mi><mspace width=\"0.25em\"></mspace><mn>23</mn>";
        assert!(mathml("5^6 \"mod\" 23 = 8").unwrap().contains(after));
        for source in ["\"queda\" &= 30", "3 × \"dias\"", "40\"ms\"", "40 \" ms\""] {
            assert!(!mathml(source).unwrap().contains("mspace"), "{source}");
        }
    }

    #[test]
    fn broken_notation_is_refused() {
        for source in [
            "{1/2", "x^", "a}", "(1 + y", "\"open", "@pink{x}", "x^2^3", "",
        ] {
            assert_eq!(mathml(source), None, "{source}");
        }
    }
}
