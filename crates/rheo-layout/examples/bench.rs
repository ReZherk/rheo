//! Prints how long each layout takes. Run it with `--release`.

use std::hint::black_box;
use std::time::Instant;

use rheo_layout::{Layout, Rect};

const ROUNDS: u32 = 10_000;

fn main() {
    let area = black_box(Rect::from_edges(0, 0, 3840, 2160));
    for layout in Layout::ALL {
        let started = Instant::now();
        for _ in 0..ROUNDS {
            black_box(layout.arrange(area, black_box(100), 8, 50));
        }
        println!(
            "{:<14} {:?} for 100 windows",
            layout.name(),
            started.elapsed() / ROUNDS
        );
    }
}
