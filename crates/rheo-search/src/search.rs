use std::cmp::Reverse;

use crate::matching::{Likeness, Score, compare};
use crate::text::{Name, Query};

/// Something that can be found, with whatever the caller needs to act on it.
pub struct Entry<T> {
    title: String,
    /// Says what to do when the entry is chosen.
    pub value: T,
    /// The title first.
    names: Vec<Name>,
    weight: u64,
    /// Whether the beginnings of its words find it.
    initials: bool,
}

impl<T> Entry<T> {
    /// An entry that is found by its title.
    pub fn new(title: &str, value: T) -> Self {
        Self {
            title: title.into(),
            value,
            names: vec![Name::new(title)],
            weight: 0,
            initials: true,
        }
    }

    /// Adds other names that also find it, such as a translation.
    pub fn with_aliases<'a>(mut self, aliases: impl IntoIterator<Item = &'a str>) -> Self {
        self.names.extend(aliases.into_iter().map(Name::new));
        self
    }

    /// Shows its title but is found only by this name.
    pub fn found_only_by(mut self, name: &str) -> Self {
        self.names = vec![Name::new(name)];
        self
    }

    /// Is not found by the beginnings of its words. For long titles, which match
    /// many things that way by chance.
    pub fn without_initials(mut self) -> Self {
        self.initials = false;
        self
    }

    /// Says how many times it was used and how many days ago the last one was.
    /// A use is worth half after a week, a third after two, and so on.
    pub fn with_usage(mut self, uses: u32, days_ago: u32) -> Self {
        self.weight = u64::from(uses) * 1_000_000 / (7 + u64::from(days_ago));
        self
    }

    /// The title, as it was given.
    pub fn title(&self) -> &str {
        &self.title
    }
}

/// The best `limit` entries for what the user has typed so far, best first.
///
/// How the text resembles the title or an alias goes first; then use; then the
/// title before the aliases, the shortest name and alphabetical order. Entries
/// that still tie keep the order in which they were given. Typos and scattered
/// letters only count when nothing better is found. Without any letter or
/// digit in `typed`, every entry is a result, all equally alike.
pub fn search<'a, T>(entries: &'a [Entry<T>], typed: &str, limit: usize) -> Vec<&'a Entry<T>> {
    look(entries, typed, limit, true)
}

/// As [`search`], but leaves out typos and scattered letters. For thousands of
/// entries, among which a guess would be right by chance.
pub fn search_surely<'a, T>(
    entries: &'a [Entry<T>],
    typed: &str,
    limit: usize,
) -> Vec<&'a Entry<T>> {
    look(entries, typed, limit, false)
}

fn look<'a, T>(
    entries: &'a [Entry<T>],
    typed: &str,
    limit: usize,
    guess: bool,
) -> Vec<&'a Entry<T>> {
    let query = Query::new(typed);
    let everything = query.letters.is_empty();
    let mut found: Vec<_> = entries
        .iter()
        .map(|entry| {
            let score = compare(&query, &entry.names, guess);
            let by_chance = |score: &Score| !entry.initials && score.likeness == Likeness::Initials;
            (score.filter(|score| !by_chance(score)), entry)
        })
        .filter(|(score, _)| everything || score.is_some())
        .collect();
    let is_vague = |score: &Option<Score>| score.is_some_and(|score| score.likeness.is_vague());
    if found.iter().any(|(score, _)| !is_vague(score)) {
        found.retain(|(score, _)| !is_vague(score));
    }
    // Stable, so that ties keep their order.
    found.sort_by_key(|(score, entry)| {
        (
            score.map(|score| (score.likeness, score.distance)),
            Reverse(entry.weight),
            score.map(|score| (score.by_alias, score.length)),
            &entry.names[0].letters,
        )
    });
    found.truncate(limit);
    found.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(titles: &[&str]) -> Vec<Entry<()>> {
        titles.iter().map(|title| Entry::new(title, ())).collect()
    }

    fn titles<'a, T>(entries: &'a [Entry<T>], typed: &str) -> Vec<&'a str> {
        let found = search(entries, typed, usize::MAX);
        found.into_iter().map(Entry::title).collect()
    }

    #[test]
    fn better_resemblance_goes_first() {
        let entries = entries(&[
            "Cooler Draw Engine",
            "Barcode Reader",
            "Visual Studio Code",
            "Codec Pack",
            "Excel",
            "Cpde",
            "Code",
        ]);
        assert_eq!(
            titles(&entries, "code"),
            [
                "Code",
                "Codec Pack",
                "Visual Studio Code",
                "Cooler Draw Engine",
                "Barcode Reader",
            ]
        );
    }

    #[test]
    fn guesses_are_offered_only_when_there_is_nothing_better() {
        let entries = entries(&["Workspace", "Word", "Wrestling Over Roads"]);
        assert_eq!(titles(&entries, "word"), ["Word"]);
        assert_eq!(titles(&entries, "wrod"), ["Word"]);
        assert_eq!(titles(&entries, "wrkspc"), ["Workspace"]);
    }

    #[test]
    fn initials_can_be_left_out() {
        let entry = || Entry::new("About this computer", ());
        let found = |entry| search(&[entry], "aboutc", 9).len();
        assert_eq!([found(entry()), found(entry().without_initials())], [1, 0]);
    }

    #[test]
    fn guesses_can_be_left_out() {
        let entries = entries(&["Workspace", "Word"]);
        let sure = |typed| search_surely(&entries, typed, 9).len();
        assert_eq!([sure("wor"), sure("wrod"), sure("wrkspc")], [2, 0, 0]);
    }

    #[test]
    fn the_shortest_goes_first_among_equals_and_then_the_alphabet() {
        let entries = entries(&["WordPad", "Word B", "Word A", "Wordle Game"]);
        assert_eq!(
            titles(&entries, "wor"),
            ["Word A", "Word B", "WordPad", "Wordle Game"]
        );
    }

    #[test]
    fn use_decides_among_equals_but_not_over_a_better_resemblance() {
        let entries = [
            Entry::new("Word", ()),
            Entry::new("WordPad", ()).with_usage(5, 0),
            Entry::new("Microsoft Word", ()).with_usage(1000, 0),
        ];
        assert_eq!(
            titles(&entries, "wo"),
            ["WordPad", "Word", "Microsoft Word"]
        );
        assert_eq!(titles(&entries, "word")[0], "Word");
    }

    #[test]
    fn recent_use_is_worth_more() {
        let entries = [
            Entry::new("Old", ()).with_usage(10, 365),
            Entry::new("New", ()).with_usage(3, 1),
            Entry::new("Extreme", ()).with_usage(u32::MAX, u32::MAX),
            Entry::new("Never", ()).with_usage(0, 0),
        ];
        assert_eq!(titles(&entries, ""), ["Extreme", "New", "Old", "Never"]);
    }

    #[test]
    fn nothing_typed_offers_everything_by_use_and_then_the_alphabet() {
        let mut entries = entries(&["zeta", "Álgebra", "beta"]);
        entries.push(Entry::new("used", ()).with_usage(1, 30));
        for typed in ["", "   ", "¿?"] {
            assert_eq!(
                titles(&entries, typed),
                ["used", "Álgebra", "beta", "zeta"],
                "{typed:?}"
            );
        }
        assert_eq!(search(&entries, "", 2).len(), 2);
    }

    #[test]
    fn an_alias_finds_the_entry_after_those_whose_title_is_alike() {
        let entries = [
            Entry::new("Cerrar ventana", 1).with_aliases(["close"]),
            Entry::new("Close", 2),
        ];
        let found = search(&entries, "close", 9);
        assert_eq!(found.iter().map(|e| e.value).collect::<Vec<_>>(), [2, 1]);
    }

    #[test]
    fn identical_entries_keep_their_order() {
        let entries = [Entry::new("Same", 1), Entry::new("same", 2)];
        for typed in ["", "same", "sa", "smae"] {
            let found = search(&entries, typed, 9);
            assert_eq!(found.iter().map(|e| e.value).collect::<Vec<_>>(), [1, 2]);
        }
    }

    #[test]
    fn no_text_is_too_strange() {
        let entries = entries(&["", "日本語", "Ω", "a\u{301}", "x".repeat(5000).as_str()]);
        let long = "x ".repeat(20_000);
        for typed in ["日", "ω", "\u{301}", "\0", "🙂", "+", long.as_str()] {
            let _ = search(&entries, typed, 5);
        }
        assert_eq!(titles(&entries, "日本"), ["日本語"]);
        assert_eq!(titles(&entries, "Á"), ["a\u{301}"]);
    }
}
