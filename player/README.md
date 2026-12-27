# rune-player

An HLS video player in Rust for [Rune](https://github.com/anomalyco/rune) apps on Android, down to Android 5.1 (Fire OS 5) on a 2016 Fire TV Stick.

Android's own player skips on old TVs where the pieces of a stream meet. On a Fire OS 6 TV we measured about 0.4 seconds at some of them, and a full second when the quality changed. This player joins them without a gap.

## How it works

```text
hls     reads the playlists
load    downloads ahead on its own thread, picks the quality, keeps trying when the connection is lost
ts      unpacks the segments into H.264 pictures and AAC frames
feed    joins the three above
clock   says which moment belongs on the screen, and lines frames up with its refresh
android decodes with the device's own chips (AMediaCodec), and plays the sound (AudioTrack)
```

A video opens in the best quality the device can show. If its first segment would take more than 3 seconds, it starts over in a lower one that suits the measured speed, before anything is on the screen. The next video starts from that speed.

Everything but `android` is plain Rust and is tested on a PC. Other platforms need their own version of that one folder.

## Use

[docs/tv.md](../docs/tv.md) shows how to add it to an app. It needs `rune::android::video_layer`, which only our Rune fork has today.

```rust
let player = rune_player::Player::new("https://example.com/video.m3u8");
player.set_waker(waker); // Called when the state changes.
player.play();
```

## What it plays

HLS version 3, on demand, H.264 with AAC in `.ts` segments. It refuses live streams, encryption and fragmented MP4 with a clear error. Sound in a separate playlist isn't supported: the video would be silent.

## It's gentle with servers

One download at a time. At most 3 retries, with growing pauses. It obeys `Retry-After`, and a held-down seek key leads to a handful of requests.

## Checks

- `cargo test`
- `adb shell setprop debug.rune.player 1` logs the state every 2 seconds; set it before the video opens.
- `debug.rune.mute 1` plays without sound.
- `debug.rune.phase <percent>` changes how long before a screen refresh a frame is handed over (50).
