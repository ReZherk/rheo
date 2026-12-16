//! An engine that seems right and does not work, for the integration tests.

fn main() {
    if std::env::args().any(|argument| argument == "--version") {
        println!("rheo {}", env!("CARGO_PKG_VERSION"));
    }
}
