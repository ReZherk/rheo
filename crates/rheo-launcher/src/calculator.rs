use rheo_render::Language;

/// Deeper than any sum that a person writes, and far from the limit of the
/// stack.
const DEEPEST: usize = 50;

/// Result of a sum, as the user would write it, or `None` if the text is not
/// one. A number alone is not.
pub(crate) fn calculate(text: &str, language: Language) -> Option<String> {
    let text = text.trim().strip_prefix('=').unwrap_or(text);
    let mut sum = Sum {
        rest: text,
        depth: 0,
        operations: 0,
    };
    let value = sum.addition()?;
    if !sum.rest.trim_start().is_empty() || sum.operations == 0 || !value.is_finite() {
        return None;
    }
    Some(write(value, language))
}

fn write(value: f64, language: Language) -> String {
    // Beyond this, numbers that are not exact would look as if they were.
    if value != 0.0 && !(1e-6..1e15).contains(&value.abs()) {
        return decimal(format!("{value:e}"), language);
    }
    let whole = value.abs().log10().max(0.0) as usize + 1;
    let text = format!("{value:.*}", 14usize.saturating_sub(whole).min(10));
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    decimal(if text == "-0" { "0" } else { text }.into(), language)
}

fn decimal(text: String, language: Language) -> String {
    match language {
        Language::English => text,
        Language::Spanish => text.replace('.', ","),
    }
}

struct Sum<'a> {
    rest: &'a str,
    depth: usize,
    operations: usize,
}

impl Sum<'_> {
    /// Takes the next character if it is one of these.
    fn take(&mut self, wanted: &[char]) -> Option<char> {
        self.rest = self.rest.trim_start();
        let next = self.rest.chars().next().filter(|c| wanted.contains(c))?;
        self.rest = &self.rest[next.len_utf8()..];
        Some(next)
    }

    fn operator(&mut self, wanted: &[char]) -> Option<char> {
        let found = self.take(wanted);
        self.operations += usize::from(found.is_some());
        found
    }

    /// Takes the next word if it is this one.
    fn word(&mut self, wanted: &str) -> bool {
        let rest = self.rest.trim_start().strip_prefix(wanted);
        let rest = rest.filter(|rest| rest.starts_with(' '));
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn addition(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        while let Some(operator) = self.operator(&['+', '-', '−']) {
            let other = self.product()?;
            value = if operator == '+' {
                value + other
            } else {
                value - other
            };
        }
        Some(value)
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.negative()?;
        loop {
            if let Some(operator) = self.operator(&['*', '×', '/', '÷']) {
                let other = self.negative()?;
                value = if matches!(operator, '*' | '×') {
                    value * other
                } else {
                    value / other
                };
            } else if self.word("de") || self.word("of") {
                // As in "15 % de 80".
                self.operations += 1;
                value *= self.negative()?;
            } else {
                return Some(value);
            }
        }
    }

    fn negative(&mut self) -> Option<f64> {
        if self.take(&['-', '−']).is_some() {
            self.deeper(Self::negative).map(|value| -value)
        } else {
            self.power()
        }
    }

    fn power(&mut self) -> Option<f64> {
        let mut value = self.single()?;
        while self.operator(&['%']).is_some() {
            value /= 100.0;
        }
        if self.operator(&['^']).is_some() {
            // From the right: 2^3^2 is 2^9.
            value = value.powf(self.deeper(Self::negative)?);
        }
        Some(value)
    }

    fn single(&mut self) -> Option<f64> {
        if self.take(&['(']).is_some() {
            let value = self.deeper(Self::addition)?;
            return self.take(&[')']).map(|_| value);
        }
        let rest = self.rest.trim_start();
        let is_part = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',');
        let end = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
        let (number, rest) = rest.split_at(end);
        self.rest = rest;
        // Thousands are not separated, so either sign is the decimal one.
        number.replace(',', ".").parse().ok()
    }

    fn deeper(&mut self, part: fn(&mut Self) -> Option<f64>) -> Option<f64> {
        if self.depth == DEEPEST {
            return None;
        }
        self.depth += 1;
        let value = part(self);
        self.depth -= 1;
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_are_solved_in_the_usual_order() {
        for (text, expected) in [
            ("2+2", "4"),
            ("2 + 3 * 4", "14"),
            ("(2 + 3) * 4", "20"),
            ("10 / 4", "2,5"),
            ("1,5 + 1.5", "3"),
            ("0.1 + 0.2", "0,3"),
            ("2^3^2", "512"),
            ("-2^2", "-4"),
            ("2^-1", "0,5"),
            ("5 - -3", "8"),
            ("15 % de 80", "12"),
            ("15% of 80", "12"),
            ("=7×6", "42"),
            ("1/3", "0,3333333333"),
            ("1000000 * 3", "3000000"),
            ("2^64", "1,8446744073709552e19"),
            ("3 - 3", "0"),
        ] {
            let found = calculate(text, Language::Spanish);
            assert_eq!(found.as_deref(), Some(expected), "{text}");
        }
        let english = calculate("10 / 4", Language::English);
        assert_eq!(english.as_deref(), Some("2.5"));
    }

    #[test]
    fn anything_else_is_not_a_sum() {
        for text in [
            "",
            "=",
            "42",
            "-42",
            "1.2.3 + 1",
            "2 +",
            "* 2",
            "(2 + 3",
            "2 + 3)",
            "7-Zip",
            "c++",
            "1/0",
            "0/0",
            "5 de",
            "excel",
            "2 2",
        ] {
            assert_eq!(calculate(text, Language::Spanish), None, "{text}");
        }
        let deep = "(".repeat(100_000);
        assert_eq!(calculate(&deep, Language::Spanish), None);
        assert_eq!(calculate(&"-".repeat(100_000), Language::Spanish), None);
    }
}
