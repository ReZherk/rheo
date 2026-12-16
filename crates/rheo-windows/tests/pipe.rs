//! Named pipe behaviour against the real system.

#![allow(clippy::unwrap_used)]

use std::io::{ErrorKind, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use rheo_windows::{PipeServer, Stopper, call, pipe_name};

const TIMEOUT: Duration = Duration::from_secs(10);

fn unique_name() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let unique = NEXT.fetch_add(1, Ordering::Relaxed);
    pipe_name(Some(&PathBuf::from(format!(
        "test-{}-{unique}",
        std::process::id()
    ))))
}

fn echo_server(name: &str) -> (Stopper, thread::JoinHandle<std::io::Result<()>>) {
    let server = PipeServer::bind(name).unwrap();
    let stopper = server.stopper();
    let thread = thread::spawn(move || {
        server.serve(|request| {
            let mut response = request.to_vec();
            response.push(b'\n');
            response
        })
    });
    (stopper, thread)
}

#[test]
fn a_client_that_leaves_before_the_server_starts_does_no_harm() {
    let name = unique_name();
    let server = PipeServer::bind(&name).unwrap();
    drop(std::fs::File::open(&name).unwrap());
    let stopper = server.stopper();
    let thread = thread::spawn(move || server.serve(|request| [request, b"\n"].concat()));
    assert_eq!(call(&name, b"hello\n", TIMEOUT).unwrap(), b"hello");
    stopper.stop();
    thread.join().unwrap().unwrap();
}

#[test]
fn answers_several_clients_and_stops_while_idle() {
    let name = unique_name();
    let (stopper, thread) = echo_server(&name);
    let clients: Vec<_> = (0..8)
        .map(|n| {
            let name = name.clone();
            thread::spawn(move || {
                // Larger than the pipe buffer, to exercise partial transfers.
                let text = format!("{n}").repeat(20_000);
                let answer = call(&name, format!("{text}\n").as_bytes(), TIMEOUT).unwrap();
                assert_eq!(answer, text.as_bytes());
            })
        })
        .collect();
    for client in clients {
        client.join().unwrap();
    }
    stopper.stop();
    thread.join().unwrap().unwrap();
    assert_eq!(
        call(&name, b"x\n", TIMEOUT).unwrap_err().kind(),
        ErrorKind::NotFound
    );
}

#[test]
fn only_one_server_can_own_a_name() {
    let name = unique_name();
    let first = PipeServer::bind(&name).unwrap();
    assert_eq!(
        PipeServer::bind(&name).unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    drop(first);
    PipeServer::bind(&name).unwrap();
}

#[test]
fn silent_and_oversized_clients_do_not_block_the_next_one() {
    let name = unique_name();
    let (stopper, thread) = echo_server(&name);

    let silent = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&name)
        .unwrap();
    let started = Instant::now();
    assert_eq!(call(&name, b"hello\n", TIMEOUT).unwrap(), b"hello");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    drop(silent);

    assert!(call(&name, &vec![b'x'; 200 * 1024], TIMEOUT).is_err());
    assert_eq!(call(&name, b"again\n", TIMEOUT).unwrap(), b"again");

    // Stopping also interrupts a conversation in progress.
    let mut half = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&name);
    while half.is_err() {
        thread::yield_now();
        half = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&name);
    }
    half.unwrap().write_all(b"no newline").unwrap();
    stopper.stop();
    thread.join().unwrap().unwrap();
}

#[test]
fn isolated_instances_get_distinct_stable_names() {
    let a = PathBuf::from(r"C:\Temp\A");
    assert_eq!(
        pipe_name(Some(&a)),
        pipe_name(Some(&PathBuf::from(r"c:\temp\a")))
    );
    assert_ne!(pipe_name(Some(&a)), pipe_name(None));
}
