//! Prints how long each layout takes. Run it with `--release`.

use std::hint::black_box;
use std::time::Instant;

use rheo_layout::{Layout, Main, Rect, Slot};

const MAIN: Main = Main {
    count: 1,
    percent: 50,
};
const ROUNDS: u32 = 200;

fn main() {
    let area = black_box(Rect::from_edges(0, 0, 3840, 2160));
    // With the second size nothing fits, which is the slowest case.
    for min in [20, 900] {
        let slots = black_box(vec![
            Slot {
                min_width: min,
                min_height: min,
                ..Slot::default()
            };
            100
        ]);
        for layout in Layout::ALL {
            let started = Instant::now();
            for _ in 0..ROUNDS {
                black_box(layout.arrange(area, &slots, 8, MAIN));
            }
            println!(
                "{:<14} {:?} for 100 windows of {min} px",
                layout.name(),
                started.elapsed() / ROUNDS
            );
        }
    }
}
