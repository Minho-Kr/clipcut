[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

# clipcut — quick video edits without learning ffmpeg flags

clipcut is a small command-line tool that drives the ffmpeg you already have installed. You say what you want ("make this fit in 10 MB", "cut the silent parts", "keep these five scenes") and clipcut works out the bitrates, filter graphs and two-pass encodes for you. Add `--show-cmd` and it prints the exact ffmpeg commands, so you can learn from them or reuse them.

## Killer features

- **Fit to a file size** — `clipcut fit video.mp4 --preset discord` compresses to a target size with a two-pass encode. The budget accounts for audio and container overhead, the audio bitrate and resolution are lowered automatically when the budget is tight, and the result is checked: if it comes out over the target, clipcut retries once at a lower bitrate. Presets: `discord` (10 MB), `email` (25 MB), `kakao` (300 MB).
- **Auto-cut silence** — `clipcut silence talk.mp4` listens with ffmpeg's `silencedetect`, keeps a little padding around every sound so words are not clipped, and writes a tighter video. `--dry-run` only prints the kept segments, and `--edl-out` saves them as an editable cut list.
- **Cut lists (EDL)** — `clipcut edl video.mp4 cuts.txt --chapters` cuts and joins any number of segments from a plain text file in one command, and can turn the labels into chapter markers. Use `--copy` for a fast, lossless version.

## Features

- `info` — duration, resolution, fps, codecs and bitrates (from ffprobe's JSON; `--json` for the raw data)
- `trim` — flexible times (`90`, `90s`, `1:05`, `00:01:05.5`, `1m30s`, `500ms`), start/end or start/duration; lossless stream copy by default with a note telling you which keyframe the cut really starts at, `--precise` for a frame-accurate re-encode
- `concat` — checks codecs, resolution, pixel format, frame rate and audio format; joins losslessly when they match, otherwise re-encodes everything to a common format (scaling with letterboxing, adding silence for clips without audio)
- `gif` — two-stage palette (`palettegen`/`paletteuse`) GIFs with `--fps` and `--width`
- `thumbs` — contact sheet of N evenly spaced frames (`-n`, `--cols`, `--width`)
- `audio extract` / `audio mute` — format from the output extension (m4a, mp3, wav, flac, opus); copies the stream when no conversion is needed
- Finds ffmpeg/ffprobe on `PATH`, via `$CLIPCUT_FFMPEG` or with `--ffmpeg`/`--ffprobe`
- Never overwrites a file unless you pass `-y`, and refuses to write over an input
- Works on Windows, macOS and Linux (pure Rust; needs ffmpeg and ffprobe)

## Install

You need [ffmpeg](https://ffmpeg.org) (with ffprobe) and a Rust toolchain.

```sh
cargo build --release
# binary: target/release/clipcut  (clipcut.exe on Windows)
```

Copy the binary somewhere on your `PATH`.

## Usage

```sh
clipcut info clip.mp4
clipcut trim clip.mp4 -s 1:05 -e 1:20            # lossless, writes clip_trim.mp4
clipcut trim clip.mp4 -s 2.5s -d 4 --precise -o part.mp4
clipcut concat intro.mp4 main.mov outro.avi -o full.mp4
clipcut gif clip.mp4 -s 1 -d 3 --fps 10 --width 320
clipcut thumbs clip.mp4 -n 12 --cols 4
clipcut audio extract clip.mp4 -o voice.mp3
clipcut audio mute clip.mp4
clipcut fit big.mp4 --size 8MB
clipcut fit big.mp4 --preset discord
clipcut silence talk.mp4 --threshold -35 --min-silence 0.6 --pad 0.1
clipcut silence talk.mp4 --dry-run --edl-out talk.edl
clipcut edl video.mp4 cuts.txt --chapters -o highlights.mp4
clipcut --show-cmd trim clip.mp4 -s 2.5 -d 4
```

Sample output:

```text
$ clipcut info clip.mp4
File:      clip.mp4 (289.1 KB)
Container: mov,mp4,m4a,3gp,3g2,mj2
Duration:  0:12.000 (12.000 s)
Bitrate:   193 kbps
Video:     h264 1280x720 @ 30.000 fps (yuv420p, 114 kbps)
Audio:     aac 44100 Hz, 1 ch, 69 kbps

$ clipcut fit big.mp4 --size 2MB
Target 2.00 MB for 0:10.000: video 1388 kbps, audio 128 kbps
Pass 1/2 (analysis)…
Pass 2/2 (encode)…
✔ wrote big_2MB.mp4 (1.90 MB of 2.00 MB target, 5.1% of the original)

$ clipcut silence talk.mp4 --dry-run
Listening for silence below -30 dB longer than 0.5s…
Found 3 silent stretch(es).
3 segment(s), 0:06.250 of 0:12.000:
    1  0:00.000 → 0:02.150  (2.15s)
    2  0:03.850 → 0:05.650  (1.80s)
    3  0:08.350 → 0:10.650  (2.30s)

$ clipcut --show-cmd trim clip.mp4 -s 2.5s -d 4
$ /usr/bin/ffprobe -v error -print_format json -show_format -show_streams clip.mp4
$ /usr/bin/ffmpeg -hide_banner -loglevel error -y -stats -ss 2.5 -i clip.mp4 -t 4 -map '0:v?' -map '0:a?' -c copy -avoid_negative_ts make_zero clip_trim.mp4
✔ wrote clip_trim.mp4 (157.9 KB, 0:06.590)
  note: lossless copy starts at the keyframe at 0:00.000 (2.50s before your start); add --precise for an exact cut
```

### Cut list format

```text
# lines starting with #, // or ; are comments
0:05-0:12      Intro
1:30+20s       Demo          (start + duration)
2:40-end       Outro         (to the end of the file)
```

Each line is `start-end` or `start+duration`, followed by an optional label. Write `end` (or nothing) after the dash to go to the end of the file. Segments are joined in the order they are listed. With `--chapters` each segment becomes a chapter named after its label ("Part N" if there is none).

### Notes

- Size presets use decimal megabytes (1 MB = 1,000,000 bytes) to stay on the safe side. Upload limits of apps change over time, so check the current limit; `--size` takes any value (`8MB`, `8MiB`, `500KB`).
- Some mail services count the encoded size of attachments, which is larger than the file itself, so a target a bit below the limit (for example `--size 18MB`) is safer for email.
- `--copy` modes and the default `trim` are lossless but can only cut at keyframes; the re-encoding modes are frame-accurate.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option. Unless you explicitly state otherwise, any contribution you submit for inclusion in this project, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
