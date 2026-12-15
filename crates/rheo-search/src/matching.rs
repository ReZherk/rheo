use crate::text::{Name, Query};

/// How what the user typed resembles a name, from best to worst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Likeness {
    /// It is the name.
    Exact,
    /// The name starts with it.
    Prefix,
    /// Words of the name start with it: `code` in Visual Studio Code.
    WordStart,
    /// It is made of beginnings of words: `vsc` or `vscode`.
    Initials,
    /// It is inside a word: `shop` in Photoshop.
    Inside,
    /// A word starts almost like it: `exel` in Excel.
    Typo,
    /// Its letters appear in order, not far apart: `cnfg` in Configuración.
    Letters,
}

impl Likeness {
    /// More of a guess than a find.
    pub(crate) fn is_vague(self) -> bool {
        self >= Self::Typo
    }
}

/// A resemblance and its distance, as in [`Score`].
type Match = (Likeness, usize);

const MOST_TYPOS: usize = 2;

/// How good a result is. The lowest is the best.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Score {
    pub(crate) likeness: Likeness,
    /// For the vague resemblances, how far they are from a good one.
    pub(crate) distance: usize,
    /// The title was not enough: it took another name.
    pub(crate) by_alias: bool,
    /// Letters of the name.
    pub(crate) length: usize,
}

/// Compares the whole query with the names of an entry, its title first.
/// `None` if they have nothing to do with each other, or if the query is empty.
/// Without `guess`, what is too vague does not count, and it is much faster.
pub(crate) fn compare(query: &Query, names: &[Name], guess: bool) -> Option<Score> {
    let letters = &query.letters[..];
    if letters.is_empty() {
        return None;
    }
    let score = |index: usize, (likeness, distance)| Score {
        likeness,
        distance,
        by_alias: index > 0,
        length: names[index].letters.len(),
    };
    let together = names
        .iter()
        .enumerate()
        .filter_map(|(index, name)| Some(score(index, compare_name(letters, name, guess)?)))
        .min();
    if query.words.len() < 2 {
        return together;
    }
    // Each word may be in a different name, so that a translation helps with
    // the words it has. The result is as good as the worst of them.
    let apart = query
        .words
        .iter()
        .map(|word| {
            let found = names.iter().enumerate().filter_map(|(index, name)| {
                let (likeness, distance) = compare_word(word, name, guess)?;
                Some((likeness, distance, index > 0))
            });
            found.min()
        })
        .try_fold(score(0, (Likeness::WordStart, 0)), |worst, word| {
            let (likeness, distance, by_alias) = word?;
            let (likeness, distance) = (likeness, distance).max((worst.likeness, worst.distance));
            Some(Score {
                likeness,
                distance,
                by_alias: worst.by_alias || by_alias,
                ..worst
            })
        });
    together.into_iter().chain(apart).min()
}

fn compare_name(letters: &[char], name: &Name, guess: bool) -> Option<Match> {
    if name.letters == letters {
        Some((Likeness::Exact, 0))
    } else if name.letters.starts_with(letters) {
        Some((Likeness::Prefix, 0))
    } else {
        compare_word(letters, name, guess)
    }
}

fn compare_word(word: &[char], name: &Name, guess: bool) -> Option<Match> {
    // Typos allow for that much, and nothing else for any.
    if word.len() > name.letters.len() + MOST_TYPOS {
        return None;
    }
    if name.tails().any(|(_, tail)| tail.starts_with(word)) {
        Some((Likeness::WordStart, 0))
    } else if has_initials(word, name) {
        Some((Likeness::Initials, 0))
    } else if is_inside_a_word(word, name) {
        Some((Likeness::Inside, 0))
    } else if !guess {
        None
    } else if let Some(distance) = typos(word, name) {
        Some((Likeness::Typo, distance))
    } else {
        spread(word, name).map(|spread| (Likeness::Letters, spread))
    }
}

/// Whether `word` can be cut into pieces that start words of the name, in
/// order.
fn has_initials(word: &[char], name: &Name) -> bool {
    // Where the last letter may be, after placing each one.
    let mut ends: Vec<usize> = Vec::new();
    for (index, letter) in word.iter().enumerate() {
        let first = ends.first().copied();
        ends = (0..name.letters.len())
            .filter(|&place| {
                let follows = place > 0 && ends.binary_search(&(place - 1)).is_ok();
                let starts = name.starts[place]
                    && (index == 0 || first.is_some_and(|previous| previous < place));
                name.letters[place] == *letter && (follows || starts)
            })
            .collect();
        if ends.is_empty() {
            return false;
        }
    }
    true
}

fn is_inside_a_word(word: &[char], name: &Name) -> bool {
    name.letters
        .windows(word.len())
        .enumerate()
        .any(|(index, window)| {
            window == word && !name.starts[index + 1..index + word.len()].contains(&true)
        })
}

/// How many mistakes separate `word` from the start of a word of the name, if
/// they are few enough. Counts double, plus one if that word goes on.
fn typos(word: &[char], name: &Name) -> Option<usize> {
    let allowed = match word.len() {
        _ if word.iter().any(|letter| letter.is_numeric()) => return None,
        0..4 => return None,
        4..8 => 1,
        _ => MOST_TYPOS,
    };
    name.tails()
        // The first letter is seldom mistaken for another, though it may be
        // missing, extra or swapped with the second.
        .filter(|(_, tail)| {
            word[0] == tail[0] || word[1] == tail[0] || tail.get(1) == Some(&word[0])
        })
        .filter_map(|(start, tail)| {
            let tail = &tail[..tail.len().min(word.len() + allowed)];
            distances(word, tail)
                .into_iter()
                .enumerate()
                .filter(|(length, distance)| *length > 0 && *distance <= allowed)
                .map(|(length, distance)| {
                    2 * distance + usize::from(!name.ends_word(start + length))
                })
                .min()
        })
        .min()
}

/// Letters to add, remove, change or swap with the next one to turn `word`
/// into each beginning of `target`, from the empty one to the whole.
fn distances(word: &[char], target: &[char]) -> Vec<usize> {
    let mut before = Vec::new();
    let mut last: Vec<usize> = (0..=target.len()).collect();
    for i in 0..word.len() {
        let mut row = vec![i + 1];
        for j in 0..target.len() {
            let change = last[j] + usize::from(word[i] != target[j]);
            let mut best = change.min(last[j + 1] + 1).min(row[j] + 1);
            if i > 0 && j > 0 && word[i] == target[j - 1] && word[i - 1] == target[j] {
                best = best.min(before[j - 1] + 1);
            }
            row.push(best);
        }
        before = std::mem::replace(&mut last, row);
    }
    last
}

/// How many other letters there are among those of `word`, when they appear in
/// order from the start of some word of the name.
fn spread(word: &[char], name: &Name) -> Option<usize> {
    if word.len() < 3 {
        return None;
    }
    name.tails()
        .filter(|(_, tail)| tail[0] == word[0])
        .filter_map(|(_, tail)| {
            let mut places = tail.iter();
            for letter in word {
                places.find(|other| *other == letter)?;
            }
            Some(tail.len() - places.len() - word.len())
        })
        // More than that is a coincidence.
        .filter(|spread| *spread <= word.len())
        .min()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn likeness(query: &str, name: &str) -> Option<Likeness> {
        compare(&Query::new(query), &[Name::new(name)], true).map(|score| score.likeness)
    }

    #[test]
    fn each_way_of_typing_a_name_is_recognized() {
        for (query, name, expected) in [
            ("excel", "Excel", Likeness::Exact),
            ("7zip", "7-Zip", Likeness::Exact),
            ("power point", "PowerPoint", Likeness::Exact),
            ("notepad++", "Notepad++", Likeness::Exact),
            ("notepad", "Notepad++", Likeness::Prefix),
            ("visual st", "Visual Studio Code", Likeness::Prefix),
            ("code", "Visual Studio Code", Likeness::WordStart),
            ("code vis", "Visual Studio Code", Likeness::WordStart),
            ("shell", "Windows PowerShell", Likeness::WordStart),
            ("powershell win", "Windows PowerShell", Likeness::WordStart),
            ("vsc", "Visual Studio Code", Likeness::Initials),
            ("vscode", "Visual Studio Code", Likeness::Initials),
            ("vs code", "Visual Studio Code", Likeness::Initials),
            ("ps", "PowerShell", Likeness::Initials),
            ("shop", "Photoshop", Likeness::Inside),
            ("exel", "Excel", Likeness::Typo),
            ("wrod", "Microsoft Word", Likeness::Typo),
            ("estudio", "Visual Studio Code", Likeness::Typo),
            ("calcualdroa", "Calculadora", Likeness::Typo),
            ("visaul code", "Visual Studio Code", Likeness::Typo),
            ("cnfg", "Configuración", Likeness::Letters),
            ("clcldra", "Calculadora", Likeness::Letters),
        ] {
            assert_eq!(likeness(query, name), Some(expected), "{query} in {name}");
        }
    }

    #[test]
    fn unrelated_names_do_not_match() {
        for (query, name) in [
            ("", "Excel"),
            ("word", "Excel"),
            // One change is too much for a short word, and so are two for a
            // medium one.
            ("wxd", "Word"),
            ("exxxl", "Excel"),
            // A first letter that is simply another one.
            ("ford", "Word"),
            // A number is never a typo of another one.
            ("workspace 3", "Workspace 4"),
            ("office 2019", "Office 2016"),
            // One of the words is missing.
            ("visual basic", "Visual Studio Code"),
            // Across two words, starting in the middle of the first.
            ("ls", "Visual Studio"),
            ("excel for windows and much more", "Excel"),
        ] {
            assert_eq!(likeness(query, name), None, "{query} in {name}");
        }
    }

    #[test]
    fn words_may_come_from_different_names() {
        let names = ["Ir al workspace 2", "espacio de trabajo"].map(Name::new);
        for (query, by_alias) in [("ir 2", false), ("espacio 2", true)] {
            let score = compare(&Query::new(query), &names, true).unwrap();
            assert_eq!(score.likeness, Likeness::WordStart, "{query}");
            assert_eq!(score.by_alias, by_alias, "{query}");
        }
        assert_eq!(compare(&Query::new("espacio 3"), &names, true), None);
    }

    #[test]
    fn mistakes_are_counted_up_to_each_beginning() {
        let chars = |text: &str| text.chars().collect::<Vec<_>>();
        assert_eq!(distances(&chars("ab"), &chars("bax")), [2, 1, 1, 2]);
        assert_eq!(distances(&chars("exel"), &chars("excel")).last(), Some(&1));
        assert_eq!(distances(&chars(""), &chars("ab")), [0, 1, 2]);
    }

    #[test]
    fn every_beginning_of_a_name_finds_it() {
        for name in [
            "Visual Studio Code",
            "7-Zip",
            "Configuración",
            "C# 日本",
            "Æon",
        ] {
            for (end, c) in name.char_indices() {
                let typed = &name[..end + c.len_utf8()];
                let found = likeness(typed, name);
                assert!(
                    found <= Some(Likeness::Prefix) && found.is_some(),
                    "{typed}"
                );
            }
        }
    }
}
