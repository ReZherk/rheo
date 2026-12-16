//! An engine that starts and never answers, for the integration tests.

use std::time::Duration;

fn main() {
    if std::env::args().any(|argument| argument == "--version") {
        println!("rheo {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    // Not forever, in case nobody ends it.
    std::thread::sleep(Duration::from_secs(60));
}
