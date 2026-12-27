//! Plays a small video from a local server through the loader and the unpacker together.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use rune_player::feed::{Fed, Feed};
use rune_player::load::Limits;
use rune_player::{Format, Sample, TICKS, Track, Unit};

/// Serves the files of `tests/data/feed` and returns the address.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            std::thread::spawn(move || {
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                while let Some(Ok(first)) = lines.next() {
                    while lines
                        .next()
                        .is_some_and(|line| line.is_ok_and(|l| !l.is_empty()))
                    {}
                    let name = first.split(' ').nth(1).unwrap().trim_start_matches('/');
                    let path = format!("{}/tests/data/feed/{name}", env!("CARGO_MANIFEST_DIR"));
                    let body = std::fs::read(path).unwrap();
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                    if stream
                        .write_all(&[head.as_bytes(), &body].concat())
                        .is_err()
                    {
                        return;
                    }
                }
            });
        }
    });
    address
}

fn open(playlist: &str, max_size: (u32, u32)) -> Feed {
    let limits = Limits {
        max_size,
        max_buffer_bytes: 8 << 20,
        ahead_seconds: 30.,
        speed: None,
        patience: Duration::ZERO,
    };
    Feed::new(&format!("{}/{playlist}", serve()), limits).unwrap()
}

/// Everything up to the end.
fn pull_all(feed: &mut Feed) -> Vec<Unit> {
    let until = Instant::now() + Duration::from_secs(10);
    let mut units = Vec::new();
    while Instant::now() < until {
        match feed.pull(&mut units).unwrap() {
            Fed::Units => {}
            Fed::Waiting => std::thread::sleep(Duration::from_millis(2)),
            Fed::Ended => return units,
        }
    }
    panic!("no end after 10 seconds");
}

fn times(units: &[Unit], track: Track) -> Vec<i64> {
    let samples = units.iter().filter_map(|unit| match unit {
        Unit::Sample(sample) if sample.track == track => Some(sample.pts),
        _ => None,
    });
    let mut times: Vec<_> = samples.collect();
    times.sort_unstable();
    times
}

/// Largest distance between two samples that follow each other.
fn largest_gap(times: &[i64]) -> i64 {
    times.windows(2).map(|w| w[1] - w[0]).max().unwrap()
}

#[test]
fn segments_join_without_a_gap() {
    let mut feed = open("large.m3u8", (1920, 1080));
    let units = pull_all(&mut feed);
    let video = times(&units, Track::Video);
    assert_eq!(video.len(), 180); // 6 seconds.
    assert_eq!(largest_gap(&video), TICKS / 30);
    let audio = times(&units, Track::Audio);
    assert!(largest_gap(&audio) <= 1024 * TICKS / 48000 + 1);
    assert!((feed.duration().unwrap() - 6.).abs() < 0.1);
    assert_eq!(feed.loaded_until(), None);
}

#[test]
fn a_change_of_quality_has_no_gap() {
    // One playlist that switches in the middle, as the loader does by itself on a slow network.
    let mut feed = open("mixed.m3u8", (1920, 1080));
    let units = pull_all(&mut feed);
    let sizes: Vec<_> = units
        .iter()
        .filter_map(|unit| match unit {
            Unit::Format(Format::Video { width, height, .. }) => Some((*width, *height)),
            _ => None,
        })
        .collect();
    assert_eq!(sizes, [(320, 180), (640, 360), (320, 180)]);
    assert_eq!(largest_gap(&times(&units, Track::Video)), TICKS / 30);
}

#[test]
fn a_seek_starts_at_a_key_frame_before_the_place() {
    let mut feed = open("large.m3u8", (1920, 1080));
    pull_all(&mut feed);
    let at = 5 * TICKS / 2;
    feed.seek(at);
    let units = pull_all(&mut feed);
    assert!(matches!(units[0], Unit::Format(_)));
    let first = units.iter().find_map(|unit| match unit {
        Unit::Sample(
            sample @ Sample {
                track: Track::Video,
                ..
            },
        ) => Some(sample),
        _ => None,
    });
    let first = first.unwrap();
    assert!(first.key && first.pts <= at && first.pts > at - 3 * TICKS);
    assert_eq!(
        *times(&units, Track::Video).last().unwrap(),
        6 * TICKS - TICKS / 30
    );
}
