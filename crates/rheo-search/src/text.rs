/// A title in the form in which it is compared: lowercase, without accents,
/// spaces or punctuation, but knowing where its words start.
pub(crate) struct Name {
    pub(crate) letters: Vec<char>,
    /// For each letter, whether a word starts there. `PowerShell` is two.
    pub(crate) starts: Vec<bool>,
}

impl Name {
    pub(crate) fn new(text: &str) -> Self {
        let (mut letters, mut starts) = (Vec::new(), Vec::new());
        // Previous character, if it belongs to the same word.
        let mut previous: Option<char> = None;
        let mut rest = text.chars().filter(|c| !is_ignored(*c)).peekable();
        while let Some(c) = rest.next() {
            if !is_part_of_word(c) {
                previous = None;
                continue;
            }
            let before_lowercase = rest.peek().is_some_and(|next| next.is_lowercase());
            let start = previous.is_none_or(|previous| {
                (c.is_uppercase() && (!previous.is_uppercase() || before_lowercase))
                    || (c.is_numeric() && !previous.is_numeric())
            });
            fold(c, &mut letters);
            starts.push(start);
            // One character may become several, as in `æ`.
            starts.resize(letters.len(), false);
            previous = Some(c);
        }
        Self { letters, starts }
    }

    /// The letters from the start of each word to the end of the name.
    pub(crate) fn tails(&self) -> impl Iterator<Item = (usize, &[char])> {
        let starts = self.starts.iter().enumerate().filter(|(_, start)| **start);
        starts.map(|(index, _)| (index, &self.letters[index..]))
    }

    /// Whether a word ends right before `index`.
    pub(crate) fn ends_word(&self, index: usize) -> bool {
        self.starts.get(index).copied().unwrap_or(true)
    }
}

/// What the user typed, in the same form as [`Name`]. Only spaces and
/// punctuation separate words here, because nobody is careful with capitals.
pub(crate) struct Query {
    pub(crate) words: Vec<Vec<char>>,
    /// All the words together.
    pub(crate) letters: Vec<char>,
}

impl Query {
    pub(crate) fn new(text: &str) -> Self {
        let text: String = text.chars().filter(|c| !is_ignored(*c)).collect();
        let words: Vec<Vec<char>> = text
            .split(|c| !is_part_of_word(c))
            .filter(|word| !word.is_empty())
            .map(|word| {
                let mut letters = Vec::new();
                word.chars().for_each(|c| fold(c, &mut letters));
                letters
            })
            .collect();
        let letters = words.concat();
        Self { words, letters }
    }
}

/// `+` and `#` count because they tell Notepad++ from Notepad and C# from C.
fn is_part_of_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '+' | '#')
}

/// Accents written as a character of their own, after the letter, and
/// apostrophes, which do not separate words.
fn is_ignored(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\'' | '’')
}

/// Adds the lowercase letters without accent that stand for `c`. Covers the
/// Latin alphabets of Europe; other characters stay as they are.
fn fold(c: char, letters: &mut Vec<char>) {
    for c in c.to_lowercase().filter(|c| !is_ignored(*c)) {
        let letter = match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
            'ď' | 'đ' | 'ð' => 'd',
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
            'ĥ' | 'ħ' => 'h',
            'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
            'ĵ' => 'j',
            'ķ' => 'k',
            'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
            'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
            'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
            'ŕ' | 'ŗ' | 'ř' => 'r',
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
            'ţ' | 'ť' | 'ŧ' | 'ț' => 't',
            'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
            'ŵ' => 'w',
            'ý' | 'ÿ' | 'ŷ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            'ß' => {
                letters.push('s');
                's'
            }
            'æ' => {
                letters.push('a');
                'e'
            }
            'œ' => {
                letters.push('o');
                'e'
            }
            other => other,
        };
        letters.push(letter);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(title: &str) -> Vec<String> {
        let name = Name::new(title);
        let mut words: Vec<String> = Vec::new();
        for (letter, start) in name.letters.iter().zip(&name.starts) {
            if *start {
                words.push(String::new());
            }
            words.last_mut().unwrap().push(*letter);
        }
        words
    }

    #[test]
    fn words_start_after_spaces_symbols_capitals_and_before_numbers() {
        assert_eq!(words("Visual Studio Code"), ["visual", "studio", "code"]);
        assert_eq!(words("PowerShell 7"), ["power", "shell", "7"]);
        assert_eq!(words("HTMLEditor"), ["html", "editor"]);
        assert_eq!(words("  7-Zip (x64) "), ["7", "zip", "x", "64"]);
        assert_eq!(words("Notepad++"), ["notepad++"]);
        assert_eq!(words("User’s Guide"), ["users", "guide"]);
        assert_eq!(words(" -- "), [""; 0]);
    }

    #[test]
    fn accents_and_capitals_do_not_count() {
        let composed = Name::new("CONFIGURACIÓN de Español").letters;
        let separate = Name::new("configuracio\u{301}n DE espan\u{303}ol").letters;
        let plain: Vec<char> = "configuraciondeespanol".chars().collect();
        assert_eq!(composed, plain);
        assert_eq!(separate, plain);
        assert_eq!(Query::new("Configuración de español").letters, plain);
        assert_eq!(words("Œuvre İstanbul Æon"), ["oeuvre", "istanbul", "aeon"]);
    }

    #[test]
    fn letters_and_starts_always_correspond() {
        for title in ["", "ß", "ÆON", "İ", "日本語 アプリ", "a\u{301}", "\u{301}"] {
            let name = Name::new(title);
            assert_eq!(name.letters.len(), name.starts.len(), "{title}");
            assert_eq!(name.letters, Query::new(title).letters, "{title}");
        }
    }
}
