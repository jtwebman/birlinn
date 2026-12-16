//! Time the reading-list domain code independently of the window and renderer.
#[allow(dead_code)]
#[path = "../cli/reading-list/src/domain/mod.rs"]
mod domain;

use domain::{Filter, Library};
use std::hint::black_box;
use std::time::Instant;

const REQUESTS: [(&str, Filter, usize); 10] = [
    ("s", Filter::All, 8750),
    ("sa", Filter::All, 1250),
    ("sal", Filter::All, 1250),
    ("Salt", Filter::All, 1250),
    ("", Filter::All, 10000),
    ("HAR", Filter::All, 3750),
    ("har", Filter::Unread, 2500),
    ("har", Filter::Finished, 1250),
    (" Reed ", Filter::Finished, 1250),
    ("missing", Filter::All, 0),
];

fn batch(library: &mut Library) {
    for (query, filter, expected) in REQUESTS {
        library.search(black_box(query), black_box(filter));
        assert_eq!(black_box(&library.visible).len(), expected);
    }
}

fn main() {
    let mut library = Library::default();
    assert_eq!(library.books.len(), 10_000);
    batch(&mut library);
    let repeats = 40;
    let start = Instant::now();
    for _ in 0..repeats {
        batch(&mut library);
    }
    let ns = start.elapsed().as_nanos() / (repeats * REQUESTS.len()) as u128;
    println!("{ns}");
}
