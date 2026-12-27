//! Runs the loader against a small web server on this computer.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rune_player::load::{Limits, LoadedSegment, Loader, Next};

/// What the server does with a request.
enum Reply {
    /// Sends the data, or the part of it that was asked for.
    Data(Vec<u8>),
    Status(u16),
    /// A status with a `Retry-After` in seconds.
    Busy(u16, u32),
    Redirect(String),
    /// Promises all of the data, but closes the connection after half of it.
    Half(Vec<u8>),
    /// Sends half of the data, and then nothing until the client gives up.
    Stall(Vec<u8>),
    /// Sends the data at a number of bytes per second.
    Slow(Vec<u8>, usize),
}

#[derive(Default)]
struct Log {
    connections: usize,
    /// How often each path was asked for, without its query.
    requests: HashMap<String, usize>,
    /// How many `Stall` replies ended because the client closed the connection.
    given_up: usize,
}

struct Server {
    port: u16,
    log: Arc<Mutex<Log>>,
}

impl Server {
    /// Answers with `handler(path with query, how often the path was asked for before)`.
    fn start(handler: impl Fn(&str, usize) -> Reply + Send + Sync + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let log = Arc::new(Mutex::new(Log::default()));
        let handler = Arc::new(handler);
        let server = Server {
            port,
            log: log.clone(),
        };
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (log, handler) = (log.clone(), handler.clone());
                log.lock().unwrap().connections += 1;
                thread::spawn(move || {
                    let _ = serve(stream.unwrap(), &log, &*handler);
                });
            }
        });
        server
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    /// How often any segment was asked for.
    fn segment_requests(&self) -> usize {
        let log = self.log.lock().unwrap();
        let segments = log
            .requests
            .iter()
            .filter(|(path, _)| path.ends_with(".ts"));
        segments.map(|(_, count)| count).sum()
    }

    fn requests(&self, path: &str) -> usize {
        self.log
            .lock()
            .unwrap()
            .requests
            .get(path)
            .copied()
            .unwrap_or(0)
    }
}

/// Answers the requests of one connection.
fn serve(
    stream: TcpStream,
    log: &Mutex<Log>,
    handler: &dyn Fn(&str, usize) -> Reply,
) -> std::io::Result<()> {
    let mut input = BufReader::new(stream.try_clone()?);
    let mut output = stream;
    loop {
        let mut request = String::new();
        while !request.ends_with("\r\n\r\n") {
            if input.read_line(&mut request)? == 0 {
                return Ok(());
            }
        }
        let path = request.split(' ').nth(1).unwrap().to_string();
        let range = request.lines().find_map(|line| {
            let (name, value) = line.split_once(": bytes=")?;
            let (first, last) = value.split_once('-')?;
            name.eq_ignore_ascii_case("range")
                .then(|| first.parse::<usize>().unwrap()..=last.parse::<usize>().unwrap())
        });
        let before = {
            let mut log = log.lock().unwrap();
            let count = log
                .requests
                .entry(path.split('?').next().unwrap().into())
                .or_default();
            *count += 1;
            *count - 1
        };
        let mut head = |status: &str, length: usize| {
            write!(
                output,
                "HTTP/1.1 {status}\r\nContent-Length: {length}\r\n\r\n"
            )
        };
        match handler(&path, before) {
            Reply::Data(data) => match range {
                Some(range) => {
                    let part = &data[range];
                    head("206 Partial Content", part.len())?;
                    output.write_all(part)?;
                }
                None => {
                    head("200 OK", data.len())?;
                    output.write_all(&data)?;
                }
            },
            Reply::Status(status) => head(&format!("{status} Oops"), 0)?,
            Reply::Busy(status, wait) => {
                head(&format!("{status} Busy\r\nRetry-After: {wait}"), 0)?;
            }
            Reply::Redirect(to) => head(&format!("302 Found\r\nLocation: {to}"), 0)?,
            Reply::Half(data) => {
                head("200 OK", data.len())?;
                return output.write_all(&data[..data.len() / 2]);
            }
            Reply::Stall(data) => {
                // The client may be gone already, which counts too.
                let _ = head("200 OK", data.len());
                let _ = output.write_all(&data[..data.len() / 2]);
                let _ = input.read(&mut [0]);
                log.lock().unwrap().given_up += 1;
                return Ok(());
            }
            Reply::Slow(data, speed) => {
                head("200 OK", data.len())?;
                for part in data.chunks(speed / 20) {
                    output.write_all(part)?;
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
}

/// A media playlist with segments of 4 seconds: `0.ts?sig=secret`, `1.ts?sig=secret`...
fn media(segments: usize) -> Reply {
    let mut text = "#EXTM3U\n".to_string();
    for index in 0..segments {
        text += &format!("#EXTINF:4.0,\n{index}.ts?sig=secret\n");
    }
    Reply::Data((text + "#EXT-X-ENDLIST\n").into())
}

/// A master playlist with a variant in a folder for each of `(name, bandwidth, width, height)`.
fn master(variants: &[(&str, u32, u32, u32)]) -> Reply {
    let mut text = "#EXTM3U\n".to_string();
    for (name, bandwidth, width, height) in variants {
        text += &format!(
            "#EXT-X-STREAM-INF:BANDWIDTH={bandwidth},RESOLUTION={width}x{height}\n\
             {name}/list.m3u8?sig=secret\n"
        );
    }
    Reply::Data(text.into())
}

/// The content of a segment starts with its path.
fn segment(path: &str, bytes: usize) -> Vec<u8> {
    let mut data = path.split('?').next().unwrap().as_bytes().to_vec();
    data.resize(bytes, b' ');
    data
}

fn name(segment: &LoadedSegment) -> String {
    let start = &segment.data[..segment.data.len().min(50)];
    String::from_utf8_lossy(start).trim_end().to_string()
}

fn limits() -> Limits {
    Limits {
        max_size: (1920, 1080),
        max_buffer_bytes: 50_000_000,
        ahead_seconds: 30.0,
        speed: None,
        patience: Duration::ZERO,
    }
}

fn load(server: &Server, path: &str) -> Loader {
    Loader::new(&server.url(path), limits(), 0.0).unwrap()
}

fn next(loader: &Loader) -> Next {
    loader.next(Duration::from_secs(12))
}

fn next_segment(loader: &Loader) -> LoadedSegment {
    match next(loader) {
        Next::Segment(segment) => segment,
        other => panic!("no segment, but {other:?}"),
    }
}

/// Takes all segments, up to the end of the video.
fn all_segments(loader: &Loader) -> Vec<LoadedSegment> {
    let mut segments = Vec::new();
    loop {
        match next(loader) {
            Next::Segment(segment) => segments.push(segment),
            Next::Ended => return segments,
            other => panic!("{other:?} after {} segments", segments.len()),
        }
    }
}

fn failure(loader: &Loader) -> String {
    match next(loader) {
        Next::Failed(error) | Next::Lost(error) => {
            for word in ["127.0.0.1", "http:", "secret", "sig", "example", ".ts"] {
                assert!(!error.0.contains(word), "{error}");
            }
            error.0
        }
        other => panic!("no failure, but {other:?}"),
    }
}

/// Waits until something is true. Fails after 3 seconds.
#[track_caller]
fn wait_for(what: &str, is_true: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_true() {
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "never happened: {what}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn loads_a_whole_video_over_one_connection() {
    let server = Server::start(|path, _| match path {
        "/v/master.m3u8?sig=secret" => master(&[
            ("large", 1_000_000, 3840, 2160),
            ("low", 500_000, 426, 240),
            ("good", 1_500_000, 1280, 720),
        ]),
        "/v/good/list.m3u8?sig=secret" => media(5),
        path if path.starts_with("/v/good/") && path.ends_with(".ts?sig=secret") => {
            Reply::Data(segment(path, 1000))
        }
        _ => Reply::Status(404),
    });
    let loader = load(&server, "/v/master.m3u8?sig=secret");
    let segments = all_segments(&loader);
    let names: Vec<String> = segments.iter().map(name).collect();
    assert_eq!(
        names,
        ["0", "1", "2", "3", "4"].map(|n| format!("/v/good/{n}.ts"))
    );
    for (index, segment) in segments.iter().enumerate() {
        assert_eq!(segment.index, index);
        assert_eq!(segment.start, index as f64 * 4.0);
        assert_eq!(segment.duration, 4.0);
        assert_eq!(segment.size, Some((1280, 720)));
        assert_eq!(segment.data.len(), 1000);
    }
    assert_eq!(loader.buffered_until(), 20.0);
    assert_eq!(loader.duration(), Some(20.0));
    assert_eq!(next(&loader), Next::Ended);
    assert_eq!(server.log.lock().unwrap().connections, 1);

    let shown = format!("{loader:?} {segments:?}");
    assert!(
        !shown.contains("secret") && !shown.contains("127.0.0.1"),
        "{shown}"
    );
}

#[test]
fn starts_and_seeks_anywhere() {
    let server = Server::start(|path, _| match path {
        "/list.m3u8" => media(100),
        path => Reply::Data(segment(path, 1000)),
    });
    let loader = Loader::new(&server.url("/list.m3u8"), limits(), 41.0).unwrap();
    assert_eq!(next_segment(&loader).start, 40.0);
    assert_eq!(next_segment(&loader).start, 44.0);
    // It stays 30 seconds ahead.
    wait_for("the buffer is full", || loader.buffered_until() == 80.0);
    thread::sleep(Duration::from_millis(100));
    assert_eq!(loader.buffered_until(), 80.0);

    // A seek to what is there needs no download.
    loader.seek(61.0);
    assert_eq!(next_segment(&loader).start, 60.0);
    assert_eq!(server.requests("/15.ts"), 1);

    loader.seek(4.0);
    assert_eq!(next_segment(&loader).start, 4.0);
    loader.seek(399.0);
    assert_eq!(next_segment(&loader).start, 396.0);
    assert_eq!(next(&loader), Next::Ended);
    loader.seek(1000.0);
    assert_eq!(next(&loader), Next::Ended);
    loader.seek(-1.0);
    assert_eq!(next_segment(&loader).start, 0.0);
}

#[test]
fn seeks_and_stops_during_a_silent_download() {
    let server = Server::start(|path, _| match path {
        "/list.m3u8" => media(100),
        path if path.starts_with("/0.ts") => Reply::Stall(segment(path, 200_000)),
        path if path.starts_with("/60.ts") => Reply::Stall(segment(path, 200_000)),
        path => Reply::Data(segment(path, 1000)),
    });
    let loader = load(&server, "/list.m3u8");
    assert_eq!(loader.next(Duration::from_millis(100)), Next::Waiting);
    wait_for("the download starts", || server.requests("/0.ts") == 1);
    thread::sleep(Duration::from_millis(100)); // Half of the segment arrives.

    let start = Instant::now();
    loader.seek(80.0);
    assert_eq!(name(&next_segment(&loader)), "/20.ts");
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "took {:?}",
        start.elapsed()
    );

    loader.seek(240.0);
    wait_for("the download starts", || server.requests("/60.ts") == 1);
    let start = Instant::now();
    drop(loader);
    assert!(start.elapsed() < Duration::from_millis(500));
    wait_for("the connection closes", || {
        server.log.lock().unwrap().given_up == 2
    });
}

#[test]
fn stops_during_a_slow_download() {
    let server = Server::start(|path, _| match path {
        "/list.m3u8" => media(9),
        path => Reply::Slow(segment(path, 1_000_000), 100_000),
    });
    let loader = load(&server, "/list.m3u8");
    wait_for("the download starts", || server.requests("/0.ts") == 1);
    let start = Instant::now();
    loader.seek(20.0);
    wait_for("the next download starts", || server.requests("/5.ts") == 1);
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn tries_again_after_passing_problems() {
    let server = Server::start(|path, before| match (path, before) {
        ("/list.m3u8", 0) => Reply::Status(503),
        ("/list.m3u8", _) => media(4),
        (path, 0) if path.starts_with("/1.ts") => Reply::Half(segment(path, 200_000)),
        (path, 0) if path.starts_with("/2.ts") => Reply::Status(429),
        (path, 0 | 1) if path.starts_with("/3.ts") => Reply::Status(500),
        (path, _) => Reply::Data(segment(path, 200_000)),
    });
    let segments = all_segments(&load(&server, "/list.m3u8"));
    let names: Vec<String> = segments.iter().map(name).collect();
    assert_eq!(names, ["/0.ts", "/1.ts", "/2.ts", "/3.ts"]);
    assert!(segments.iter().all(|segment| segment.data.len() == 200_000));
    assert_eq!(server.requests("/1.ts"), 2);
    assert_eq!(server.requests("/3.ts"), 3);
}

#[test]
fn uses_another_quality_if_one_is_refused() {
    let server = Server::start(|path, _| match path {
        "/master.m3u8" => master(&[("low", 500_000, 426, 240), ("good", 1_500_000, 1280, 720)]),
        path if path.contains("list.m3u8") => media(4),
        path if path.starts_with("/good/2.ts") => Reply::Status(403),
        path => Reply::Data(segment(path, 1000)),
    });
    let segments = all_segments(&load(&server, "/master.m3u8"));
    let names: Vec<String> = segments.iter().map(name).collect();
    assert_eq!(
        names,
        ["/good/0.ts", "/good/1.ts", "/low/2.ts", "/low/3.ts"]
    );
    assert_ne!(segments[1].variant, segments[2].variant);
    assert_eq!(server.requests("/good/2.ts"), 2);
}

#[test]
fn fails_if_everything_is_refused_and_can_try_again() {
    let server = Server::start(|path, before| match path {
        "/master.m3u8" => master(&[("low", 500_000, 426, 240), ("good", 1_500_000, 1280, 720)]),
        path if path.contains("list.m3u8") => media(2),
        _ if before < 2 => Reply::Status(403),
        path => Reply::Data(segment(path, 1000)),
    });
    let loader = load(&server, "/master.m3u8");
    assert_eq!(failure(&loader), "The server answered with status 403");
    assert_eq!(server.requests("/good/0.ts"), 2);
    assert_eq!(server.requests("/low/0.ts"), 1);
    loader.seek(0.0);
    assert_eq!(next_segment(&loader).index, 0);
}

#[test]
fn follows_redirects_but_not_to_plain_http() {
    let server = Server::start(|path, _| match path {
        "/start" => Reply::Redirect("moved/list.m3u8?sig=secret".into()),
        "/moved/list.m3u8?sig=secret" => media(1),
        path if path.starts_with("/moved/0.ts") => Reply::Data(segment(path, 1000)),
        "/away" => Reply::Redirect("http://video.example/list.m3u8?sig=secret".into()),
        "/loop" => Reply::Redirect("/loop".into()),
        _ => Reply::Status(404),
    });
    let segments = all_segments(&load(&server, "/start"));
    assert_eq!(name(&segments[0]), "/moved/0.ts");
    assert!(failure(&load(&server, "/away")).contains("not https"));
    assert!(failure(&load(&server, "/loop")).contains("redirects too often"));
    let loader = Loader::new("http://video.example/?sig=secret", limits(), 0.0).unwrap();
    assert!(failure(&loader).contains("not https"));
}

#[test]
fn refuses_what_is_too_large_or_live() {
    let server = Server::start(|path, _| match path {
        "/master.m3u8" => master(&[("large", 500_000, 3840, 2160)]),
        _ => Reply::Data("#EXTM3U\n#EXTINF:4,\n0.ts?sig=secret\n".into()),
    });
    assert!(failure(&load(&server, "/master.m3u8")).contains("too large"));
    assert!(failure(&load(&server, "/live.m3u8")).contains("Live"));
}

#[test]
fn loads_parts_of_a_file() {
    let server = Server::start(|path, _| match path {
        "/list.m3u8" => Reply::Data(
            "#EXTM3U\n#EXTINF:4,\n#EXT-X-BYTERANGE:3@2\nall.ts\n\
             #EXTINF:4,\n#EXT-X-BYTERANGE:4\nall.ts\n#EXT-X-ENDLIST"
                .into(),
        ),
        _ => Reply::Data("0123456789".into()),
    });
    let segments = all_segments(&load(&server, "/list.m3u8"));
    assert_eq!(*segments[0].data, b"234");
    assert_eq!(*segments[1].data, b"5678");
}

#[test]
fn holds_no_more_than_the_memory_limit() {
    let server = Server::start(|path, _| match path {
        "/master.m3u8" => master(&[("low", 200_000, 426, 240)]),
        path if path.contains("list.m3u8") => media(9),
        path => Reply::Data(segment(path, 100_000)),
    });
    let limits = Limits {
        max_buffer_bytes: 350_000,
        ..limits()
    };
    // In the media playlist, there is no bandwidth to guess the size of the next segment from.
    for path in ["/master.m3u8", "/low/list.m3u8"] {
        let loader = Loader::new(&server.url(path), limits.clone(), 0.0).unwrap();
        wait_for("the buffer is full", || loader.buffered_until() == 12.0);
        thread::sleep(Duration::from_millis(200));
        assert_eq!(loader.buffered_until(), 12.0);
        assert_eq!(all_segments(&loader).len(), 9);
    }

    // A segment that is too large on its own still plays.
    let limits = Limits {
        max_buffer_bytes: 1000,
        ..limits
    };
    let loader = Loader::new(&server.url("/master.m3u8"), limits, 0.0).unwrap();
    assert_eq!(all_segments(&loader).len(), 9);
}

#[test]
fn starts_with_the_best_quality_and_keeps_it() {
    let server = Server::start(|path, _| match path {
        "/master.m3u8" => master(&[
            ("720", 1_500_000, 1280, 720),
            ("240", 400_000, 426, 240),
            ("1080", 4_000_000, 1920, 1080),
            ("2160", 9_000_000, 3840, 2160),
        ]),
        path if path.contains("list.m3u8") => media(20),
        path if path.starts_with("/720/") => Reply::Data(segment(path, 700_000)),
        path => Reply::Data(segment(path, 1_900_000)),
    });
    let loader = load(&server, "/master.m3u8");
    let mut segments = Vec::new();
    for index in 0..20 {
        // Like a player, only take what is needed, so that the buffer fills up.
        let full = f64::min(index as f64 * 4.0 + 28.0, 80.0);
        wait_for("the buffer is full", || loader.buffered_until() >= full);
        segments.push(next_segment(&loader));
        assert_eq!(segments[index].index, index);
    }
    let mut sizes: Vec<_> = segments
        .iter()
        .map(|segment| segment.size.unwrap().1)
        .collect();
    sizes.dedup();
    assert_eq!(sizes, [1080]);
}

#[test]
fn starts_over_again_if_the_connection_gets_slower() {
    let server = Server::start(|path, _| match path {
        "/master.m3u8" => master(&[
            ("240", 200_000, 426, 240),
            ("720", 1_500_000, 1280, 720),
            ("1080", 6_000_000, 1920, 1080),
        ]),
        path if path.contains("list.m3u8") => media(20),
        path if path.starts_with("/1080/") => Reply::Slow(segment(path, 3_000_000), 600_000),
        path if path.starts_with("/720/") => Reply::Slow(segment(path, 750_000), 200_000),
        path => Reply::Slow(segment(path, 100_000), 200_000),
    });
    let start = Instant::now();
    let loader = load(&server, "/master.m3u8");
    assert_eq!(name(&next_segment(&loader)), "/240/0.ts");
    let took = start.elapsed().as_secs_f64();
    assert!(took < 3.0, "took {took}");
    assert_eq!(server.requests("/720/0.ts"), 1);
}

#[test]
fn starts_over_in_a_lower_quality_and_goes_up_from_there() {
    // The best one is slow only at first.
    let server = Server::start(|path, before| match path {
        "/master.m3u8" => master(&[("240", 200_000, 426, 240), ("1080", 6_000_000, 1920, 1080)]),
        path if path.contains("list.m3u8") => media(20),
        path if path.starts_with("/1080/0.ts") && before == 0 => {
            Reply::Slow(segment(path, 3_000_000), 300_000)
        }
        path if path.starts_with("/240/") => Reply::Data(segment(path, 200_000)),
        path => Reply::Data(segment(path, 3_000_000)),
    });
    let start = Instant::now();
    let loader = load(&server, "/master.m3u8");
    let first = next_segment(&loader);
    assert_eq!(name(&first), "/240/0.ts");
    let took = start.elapsed().as_secs_f64();
    assert!((0.7..1.5).contains(&took), "took {took}");
    // It wasn't a switch, so the next one comes soon.
    let better = (1..6).find(|_| next_segment(&loader).size == Some((1920, 1080)));
    assert!(better.is_some());
    assert_eq!(server.requests("/1080/0.ts"), 1);
}

#[test]
fn goes_down_during_a_slow_download() {
    let server = Server::start(|path, _| match path {
        "/master.m3u8" => master(&[("240", 200_000, 426, 240), ("720", 2_000_000, 1280, 720)]),
        path if path.contains("list.m3u8") => media(3),
        path if path.starts_with("/720/") => Reply::Slow(segment(path, 1_000_000), 100_000),
        path => Reply::Data(segment(path, 100_000)),
    });
    let start = Instant::now();
    let segments = all_segments(&load(&server, "/master.m3u8"));
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "took {:?}",
        start.elapsed()
    );
    let names: Vec<String> = segments.iter().map(name).collect();
    assert_eq!(names, ["/240/0.ts", "/240/1.ts", "/240/2.ts"]);
}

#[test]
fn asks_few_times_if_everything_is_refused() {
    let server = Server::start(|path, _| match path {
        "/master.m3u8" => master(&[
            ("a", 1_500_000, 1280, 720),
            ("b", 1_400_000, 1280, 720),
            ("c", 1_300_000, 1280, 720),
            ("d", 1_200_000, 1280, 720),
            ("e", 1_100_000, 1280, 720),
        ]),
        path if path.contains("list.m3u8") => media(9),
        _ => Reply::Status(403),
    });
    failure(&load(&server, "/master.m3u8"));
    assert_eq!(server.segment_requests(), 4);
}

#[test]
fn waits_as_long_as_a_busy_server_asks() {
    for status in [429, 503] {
        let server = Server::start(move |path, before| match (path, before) {
            ("/list.m3u8", _) => media(1),
            (_, 0) => Reply::Busy(status, 2),
            (path, _) => Reply::Data(segment(path, 1000)),
        });
        let start = Instant::now();
        assert_eq!(all_segments(&load(&server, "/list.m3u8")).len(), 1);
        let time = start.elapsed().as_secs_f64();
        assert!((2.0..3.0).contains(&time), "took {time}");
        assert_eq!(server.segment_requests(), 2);
    }
}

#[test]
fn fails_if_a_busy_server_asks_for_a_long_wait() {
    let server = Server::start(|path, _| match path {
        "/master.m3u8" => master(&[("low", 500_000, 426, 240), ("good", 1_500_000, 1280, 720)]),
        path if path.contains("list.m3u8") => media(9),
        _ => Reply::Busy(503, 3600),
    });
    let loader = load(&server, "/master.m3u8");
    assert_eq!(failure(&loader), "The server is too busy");
    // Neither the other quality nor a seek makes it ask again.
    loader.seek(20.0);
    assert_eq!(failure(&loader), "The server is too busy");
    assert_eq!(server.segment_requests(), 1);
}

#[test]
fn starts_few_downloads_while_a_seek_key_is_held_down() {
    for (seeks, pause) in [(30, 50), (10, 200)] {
        let server = Server::start(|path, _| match path {
            "/list.m3u8" => media(1000),
            // Slow enough that every seek would break a download off.
            path => Reply::Slow(segment(path, 100_000), 100_000),
        });
        let loader = load(&server, "/list.m3u8");
        wait_for("the first download starts", || {
            server.requests("/0.ts") == 1
        });
        for seek in 1..=seeks {
            loader.seek(f64::from(seek) * 40.0);
            thread::sleep(Duration::from_millis(pause));
        }
        assert_eq!(next_segment(&loader).start, f64::from(seeks) * 40.0);
        // The first download, that of the first seek, the last one and the one after it, and
        // perhaps one in between.
        let requests = server.segment_requests();
        assert!(requests <= 5, "{requests} requests for {seeks} seeks");
    }
}

#[test]
fn goes_on_when_the_connection_comes_back() {
    let broken = Arc::new(AtomicBool::new(false));
    let switch = broken.clone();
    let server = Server::start(move |path, _| match path {
        "/video.m3u8" => media(3),
        _ if switch.load(Relaxed) => Reply::Status(503),
        _ => Reply::Data(segment("x", 1000)),
    });
    let patient = |seconds| Limits {
        ahead_seconds: 1.0, // So the second segment is only asked for after the first is taken.
        patience: Duration::from_secs(seconds),
        ..limits()
    };
    let loader = Loader::new(&server.url("/video.m3u8"), patient(30), 0.0).unwrap();
    wait_for("a segment", || loader.buffered_until() > 0.0);
    broken.store(true, Relaxed);
    assert_eq!(next_segment(&loader).index, 0);
    // Longer than all the tries of one round.
    thread::sleep(Duration::from_millis(7500));
    assert_eq!(loader.next(Duration::ZERO), Next::Waiting);
    broken.store(false, Relaxed);
    let rest: Vec<_> = all_segments(&loader).iter().map(|s| s.index).collect();
    assert_eq!(rest, [1, 2]);
}

#[test]
fn gives_up_on_a_silent_server_in_time() {
    let server = Server::start(|path, tries| match (path, tries) {
        ("/video.m3u8", _) => media(3),
        // Closes the connection first, then says nothing.
        (_, 0) => Reply::Half(segment("x", 1000)),
        _ => Reply::Stall(segment("x", 1000)),
    });
    let limits = Limits {
        patience: Duration::from_secs(2),
        ..limits()
    };
    let loader = Loader::new(&server.url("/video.m3u8"), limits, 0.0).unwrap();
    let start = Instant::now();
    let result = loop {
        match loader.next(Duration::from_millis(50)) {
            Next::Waiting => {}
            result => break result,
        }
    };
    assert!(matches!(result, Next::Lost(_)), "{result:?}");
    let seconds = start.elapsed().as_secs_f64();
    assert!((1.9..4.0).contains(&seconds), "{seconds}");
}

#[test]
fn a_short_rewind_downloads_nothing_again() {
    let server = Server::start(|path, _| match path {
        "/list.m3u8" => media(6),
        path => Reply::Data(segment(path, 1000)),
    });
    let limits = Limits {
        max_buffer_bytes: 6000, // Keeps three taken segments.
        ..limits()
    };
    let loader = Loader::new(&server.url("/list.m3u8"), limits, 0.0).unwrap();
    for index in 0..5 {
        assert_eq!(next_segment(&loader).index, index);
    }
    wait_for("the last segment", || loader.buffered_until() == 24.0);
    loader.seek(9.0);
    assert_eq!(loader.buffered_until(), 24.0);
    let rest: Vec<_> = all_segments(&loader).iter().map(|s| s.index).collect();
    assert_eq!(rest, [2, 3, 4, 5]);
    assert_eq!(server.segment_requests(), 6);

    // That one is gone.
    loader.seek(1.0);
    assert_eq!(next_segment(&loader).index, 0);
    assert!(server.segment_requests() > 6);
}
