//! Searches the installed applications and the Rheo commands, without opening
//! anything: `cargo run --release -p rheo-search --example search -- exel`.

use std::time::Instant;

use rheo_layout::Layout;
use rheo_search::{Entry, commands, search};
use rheo_windows::installed_apps;

fn main() -> std::io::Result<()> {
    let typed = std::env::args().skip(1).collect::<Vec<_>>().join(" ");

    let started = Instant::now();
    let apps = installed_apps()?;
    let listing = started.elapsed();

    // The value says what choosing the entry would do.
    let mut entries: Vec<Entry<String>> = apps
        .into_iter()
        .map(|app| Entry::new(&app.name, format!("open {}", app.target)))
        .collect();
    let found = entries.len();
    entries.extend(
        commands(&Layout::ALL.map(Layout::name))
            .into_iter()
            .map(|command| {
                let aliases = command.keywords.iter().copied();
                Entry::new(&command.spanish, format!("ask {:?}", command.request))
                    .with_aliases(aliases.chain([command.english.as_str()]))
            }),
    );

    let started = Instant::now();
    let results = search(&entries, &typed, 10);
    let searching = started.elapsed();

    for entry in &results {
        println!("{:<45} {}", entry.title(), entry.value);
    }
    println!(
        "\n{found} applications listed in {listing:.1?}; {} entries searched in {searching:.1?}",
        entries.len()
    );
    Ok(())
}
