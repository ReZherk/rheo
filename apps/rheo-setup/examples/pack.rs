//! Makes an installer: `pack <folder with the programs> <icon> <installer>`.
//! `scripts/package.ps1` uses it, and so do the tests.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use rheo_setup::package::{FILES, pack};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [folder, icon, installer] = &arguments[..] else {
        eprintln!("usage: pack <folder with the programs> <icon> <installer>");
        std::process::exit(2);
    };
    let folder = Path::new(folder);
    let files = FILES.map(|name| {
        let path = if name.ends_with(".ico") {
            icon.into()
        } else {
            folder.join(name)
        };
        (name, fs::read(path).unwrap())
    });
    let program = fs::read(folder.join("rheo-setup.exe")).unwrap();
    fs::write(installer, pack(&program, &files)).unwrap();
}
