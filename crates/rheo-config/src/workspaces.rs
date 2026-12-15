use std::collections::{BTreeMap, BTreeSet};

use rheo_layout::Layout;
use serde::Deserialize;

/// `[workspaces]` section: one table per workspace, named after its number.
pub type Workspaces = BTreeMap<String, Workspace>;

/// Settings of a workspace. All of them are optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Workspace {
    /// Name to show next to the number.
    pub name: String,
    /// Symbol to show with the name, such as an emoji.
    pub icon: String,
    /// Name of its layout.
    pub layout: Option<String>,
    /// Device name of the monitor where it opens.
    pub monitor: Option<String>,
    /// Executables whose windows open in it.
    pub apps: Vec<String>,
}

impl Workspace {
    /// Its layout. Validation guarantees that the name exists.
    pub fn layout(&self) -> Option<Layout> {
        Layout::from_name(self.layout.as_deref()?)
    }
}

/// Number of a workspace, if it is one.
pub(crate) fn number(name: &str) -> Option<u8> {
    let number = name.parse().ok()?;
    // "01" would be a second name for the first one.
    ((1..=9).contains(&number) && name.len() == 1).then_some(number)
}

pub(crate) fn validate(workspaces: &Workspaces) -> Result<(), String> {
    let mut assigned = BTreeSet::new();
    for (key, workspace) in workspaces {
        if number(key).is_none() {
            return Err(format!("workspaces go from 1 to 9, not {key:?}"));
        }
        if let Some(name) = &workspace.layout
            && Layout::from_name(name).is_none()
        {
            let names = Layout::ALL.map(Layout::name).join(", ");
            return Err(format!(
                "workspaces.{key}: unknown layout {name:?}; use one of {names}"
            ));
        }
        // Some emoji are made of several characters.
        if workspace.icon.chars().count() > 8 || workspace.icon.contains(char::is_control) {
            return Err(format!(
                "workspaces.{key}.icon expects one symbol, not {:?}",
                workspace.icon
            ));
        }
        for app in &workspace.apps {
            if app.trim().is_empty() || app.contains(['\\', '/']) {
                return Err(format!(
                    "workspaces.{key}.apps expects file names such as \"app.exe\", not {app:?}"
                ));
            }
            if !assigned.insert(app.to_lowercase()) {
                return Err(format!("{app:?} is assigned to more than one workspace"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::Config;

    #[test]
    fn a_workspace_is_described_by_its_number() {
        let text = "[workspaces.3]\nname = \"Web\"\nlayout = \"monocle\"\napps = [\"a.exe\"]";
        let all = Config::parse(text).unwrap().workspaces();
        assert_eq!(all[&3].name, "Web");
        assert_eq!(all[&3].layout(), Some(Layout::Monocle));
        assert_eq!(all[&3].apps, ["a.exe"]);
    }

    #[test]
    fn mistakes_are_explained() {
        for (text, clue) in [
            ("[workspaces.0]", "1 to 9"),
            ("[workspaces.10]", "1 to 9"),
            ("[workspaces.01]", "1 to 9"),
            ("[workspaces.web]", "1 to 9"),
            ("[workspaces.1]\nlayout = \"spiral\"", "spiral"),
            ("[workspaces.1]\napps = ['C:\\a.exe']", "file names"),
            ("[workspaces.1]\nwallpaper = \"x\"", "icon"),
            (
                "[workspaces.1]\napps = [\"a.exe\"]\n[workspaces.2]\napps = [\"A.exe\"]",
                "more than one",
            ),
        ] {
            let error = Config::parse(text).unwrap_err().to_string();
            assert!(error.contains(clue), "{error}");
        }
    }
}
