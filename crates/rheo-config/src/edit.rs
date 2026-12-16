use toml_edit::{DocumentMut, Item, Key, RawString, Table, TableLike, Value};

use crate::Config;

/// Changes one setting in the text of a configuration file and leaves the rest
/// as the user wrote it, comments included. `key` is dotted, e.g. `tiling.gap`.
/// `value` is written as in the file, though a text may go without quotes.
/// Without a value, the setting goes back to its default.
///
/// The result is always a valid configuration.
pub fn edit(text: &str, key: &str, value: Option<&str>) -> Result<String, String> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mark = &text[..text.len() - body.len()];
    let windows_lines = body.contains("\r\n");
    let mut document: DocumentMut = body.parse().map_err(|e| format!("{e}"))?;
    let path = Key::parse(key).map_err(|_| format!("{key:?} is not the name of a setting"))?;
    let Some((last, sections)) = path.split_last() else {
        return Err(format!("{key:?} is not the name of a setting"));
    };
    match value {
        Some(value) => {
            // A text without quotes is not valid TOML, and then it is a text.
            let value = value.parse().unwrap_or_else(|_| Value::from(value));
            set(&mut document, sections, last, value)?;
        }
        None => unset(&mut document, sections, last),
    }
    let mut result = document.to_string();
    if windows_lines {
        result = result.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    Config::parse(&result).map_err(|error| error.to_string())?;
    Ok(format!("{mark}{result}"))
}

/// A list of texts as it is written in the file, for [`edit`].
pub fn written(list: &[String]) -> String {
    let all: toml_edit::Array = list.iter().map(String::as_str).collect();
    Value::from(all).to_string()
}

fn set(
    document: &mut DocumentMut,
    sections: &[Key],
    last: &Key,
    mut value: Value,
) -> Result<(), String> {
    // What follows the last section belongs to it, so a new one goes after it.
    let trailing = document.trailing().clone();
    let mut created = false;
    let mut table: &mut dyn TableLike = document.as_table_mut();
    for name in sections {
        let item = table.entry(name.get()).or_insert_with(|| {
            let mut section = Table::new();
            if !created {
                let before = trailing.as_str().unwrap_or_default();
                section.decor_mut().set_prefix(format!("{before}\n"));
            }
            created = true;
            Item::Table(section)
        });
        table = item
            .as_table_like_mut()
            .ok_or_else(|| format!("{:?} is not a section", name.get()))?;
    }
    match table.get_mut(last.get()).and_then(Item::as_value_mut) {
        Some(old) => {
            // Where the comment of the line is.
            *value.decor_mut() = old.decor().clone();
            *old = value;
        }
        None => {
            table.insert(last.get(), Item::Value(value));
        }
    }
    if created {
        document.set_trailing(RawString::from(""));
    }
    Ok(())
}

fn unset(document: &mut DocumentMut, sections: &[Key], last: &Key) {
    let mut table: &mut dyn TableLike = document.as_table_mut();
    for name in sections {
        let Some(section) = table.get_mut(name.get()) else {
            return;
        };
        let Some(section) = section.as_table_like_mut() else {
            return;
        };
        table = section;
    }
    table.remove(last.get());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EXAMPLE;

    #[test]
    fn the_rest_of_the_file_stays_as_it_was() {
        let text = "# Mine\n[tiling]\ngap = 4 # narrow\n\n[log]\nlevel = \"warn\"\n";
        let changed = edit(text, "tiling.gap", Some("12")).unwrap();
        assert_eq!(changed, text.replace("gap = 4", "gap = 12"));
        assert_eq!(edit(text, "tiling.gap", Some("4")).unwrap(), text);
    }

    #[test]
    fn texts_need_no_quotes() {
        let changed = edit("", "tiling.layout", Some("grid")).unwrap();
        assert_eq!(Config::parse(&changed).unwrap().tiling.layout, "grid");
        assert_eq!(
            changed,
            edit("", "tiling.layout", Some("\"grid\"")).unwrap()
        );
    }

    #[test]
    fn a_new_section_does_not_take_the_comments_of_another() {
        let text = "[keyboard.bindings]\n# \"super+q\" = \"close\"\n";
        let changed = edit(text, "tiling.gap", Some("3")).unwrap();
        assert!(changed.starts_with(text), "{changed}");
        assert_eq!(Config::parse(&changed).unwrap().tiling.gap, 3);
    }

    #[test]
    fn a_list_keeps_its_texts_whatever_they_have() {
        let apps = [r"C:\It's here\a.exe", "{6D80}\\\"x", "ñ!App"].map(String::from);
        let text = edit("", "dock.apps", Some(&written(&apps))).unwrap();
        assert_eq!(Config::parse(&text).unwrap().dock.apps, apps);
        let text = edit(&text, "dock.apps", Some(&written(&[]))).unwrap();
        assert!(Config::parse(&text).unwrap().dock.apps.is_empty());
        for wrong in [r#"["a", "A"]"#, r#"[" "]"#] {
            assert!(edit("", "dock.apps", Some(wrong)).is_err());
        }
    }

    #[test]
    fn without_a_value_the_default_returns() {
        let text = "[tiling]\ngap = 4\nenabled = true\n";
        let changed = edit(text, "tiling.gap", None).unwrap();
        assert_eq!(changed, "[tiling]\nenabled = true\n");
        assert_eq!(edit(text, "bar.enabled", None).unwrap(), text);
    }

    #[test]
    fn nonsense_changes_nothing() {
        for (key, value) in [
            ("tiling.gap", "900"),
            ("tiling.gap", "wide"),
            ("tiling.gpa", "3"),
            ("schema_version", "2"),
            ("schema_version.x", "2"),
            ("", "1"),
            ("a..b", "1"),
        ] {
            assert!(edit(EXAMPLE, key, Some(value)).is_err(), "{key} = {value}");
        }
    }

    #[test]
    fn marks_and_line_endings_are_kept() {
        let text = "\u{feff}[bar]\r\nenabled = false\r\n";
        let changed = edit(text, "bar.enabled", Some("true")).unwrap();
        assert_eq!(changed, "\u{feff}[bar]\r\nenabled = true\r\n");
    }

    #[test]
    fn the_example_can_be_the_start() {
        let changed = edit(EXAMPLE, "launcher.files", Some("false")).unwrap();
        assert_eq!(changed.lines().count(), EXAMPLE.lines().count());
        assert!(!Config::parse(&changed).unwrap().launcher.files);
    }
}
