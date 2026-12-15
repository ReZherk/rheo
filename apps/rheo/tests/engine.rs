//! Life cycle of the engine.

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;

use common::Home;
use rheo_ipc::{Request, Response, decode};

#[test]
fn starts_without_configuration_answers_and_stops_cleanly() {
    let home = Home::new();
    let engine = home.start();
    let status = engine.status();
    assert_eq!(
        (status.mode.as_str(), status.safe_mode),
        ("compatible", false)
    );
    assert!(status.monitors >= 1);
    assert_eq!(status.config_problem, None);

    assert_eq!(engine.ask(Request::Pause), Response::Done);
    assert_eq!(engine.status().mode, "paused");
    assert_eq!(engine.ask(Request::Resume), Response::Done);
    assert_eq!(engine.status().mode, "compatible");
    assert!(matches!(
        engine.ask(Request::Windows),
        Response::Windows { .. }
    ));

    let garbage = engine.try_ask(b"not json\n").unwrap();
    assert!(matches!(decode(&garbage).unwrap(), Response::Error { .. }));

    engine.stop();
    let journal = fs::read_to_string(home.0.join("journal.toml")).unwrap();
    assert!(journal.contains("running = false"), "{journal}");
}

#[test]
fn a_second_engine_refuses_to_start_and_leaves_the_first_alone() {
    let home = Home::new();
    let engine = home.start();
    let journal = fs::read_to_string(home.0.join("journal.toml")).unwrap();
    assert_eq!(home.command().status().unwrap().code(), Some(1));
    assert_eq!(
        fs::read_to_string(home.0.join("journal.toml")).unwrap(),
        journal
    );
    engine.stop();
}

#[test]
fn a_broken_configuration_never_prevents_starting_or_replaces_a_good_one() {
    let home = Home::new();
    home.write_config("nonsense");
    let engine = home.start();
    assert!(
        engine
            .status()
            .config_problem
            .unwrap()
            .contains("config.toml")
    );

    home.write_config("[windows]\nignore_classes = [\"X\"]");
    assert_eq!(engine.ask(Request::Reload), Response::Done);
    assert_eq!(engine.status().config_problem, None);

    home.write_config("[windows]\nignore_clases = []");
    assert!(matches!(
        engine.ask(Request::Reload),
        Response::Error { .. }
    ));
    assert!(
        engine
            .status()
            .config_problem
            .unwrap()
            .contains("ignore_clases")
    );
    engine.stop();
}

#[test]
fn repeated_crashes_start_safe_mode_and_a_clean_stop_ends_it() {
    let home = Home::new();
    for _ in 0..3 {
        let engine = home.start();
        assert!(!engine.status().safe_mode);
        engine.crash();
    }
    let engine = home.start();
    let status = engine.status();
    assert_eq!((status.mode.as_str(), status.safe_mode), ("paused", true));
    engine.stop();
    let engine = home.start();
    assert!(!engine.status().safe_mode);
    engine.stop();
}
