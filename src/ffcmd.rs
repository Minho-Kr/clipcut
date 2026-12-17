//! Pure builders for ffmpeg argument lists (no process spawning here, so they are testable).

use crate::silence::Span;
use crate::timefmt::ff_time;

/// Encoders available in the user's ffmpeg build.
#[derive(Debug, Clone, PartialEq)]
pub struct Encoders {
    /// Preferred video encoder, usually `libx264`.
    pub video: String,
}

impl Encoders {
    pub fn from_list(list: &str) -> Self {
        let has = |name: &str| list.lines().any(|l| l.split_whitespace().nth(1) == Some(name));
        let video = ["libx264", "libopenh264", "h264_videotoolbox", "mpeg4"]
            .iter()
            .find(|e| has(e))
            .unwrap_or(&"mpeg4")
            .to_string();
        Encoders { video }
    }

    /// Quality-based video encoding arguments.
    pub fn video_quality_args(&self) -> Vec<String> {
        match self.video.as_str() {
            "libx264" => s(&["-c:v", "libx264", "-preset", "medium", "-crf", "20", "-pix_fmt", "yuv420p"]),
            "mpeg4" => s(&["-c:v", "mpeg4", "-q:v", "3"]),
            other => s(&["-c:v", other, "-b:v", "4M", "-pix_fmt", "yuv420p"]),
        }
    }
}

pub fn s(a: &[&str]) -> Vec<String> {
    a.iter().map(|x| x.to_string()).collect()
}

pub const AUDIO_AAC: [&str; 4] = ["-c:a", "aac", "-b:a", "160k"];

/// Arguments for trimming. Stream copy (fast, lossless, cuts snap to keyframes) unless `precise`.
pub fn trim_args(input: &str, output: &str, start: f64, dur: Option<f64>, precise: bool, enc: &Encoders) -> Vec<String> {
    let mut a = s(&["-ss", &ff_time(start), "-i", input]);
    if let Some(d) = dur {
        a.extend(s(&["-t", &ff_time(d)]));
    }
    a.extend(s(&["-map", "0:v?", "-map", "0:a?"]));
    if precise {
        a.extend(enc.video_quality_args());
        a.extend(s(&AUDIO_AAC));
    } else {
        a.extend(s(&["-c", "copy", "-avoid_negative_ts", "make_zero"]));
    }
    a.push(output.to_string());
    a
}

/// Filter graph for a high-quality GIF (palette generated from the clip itself).
pub fn gif_filter(fps: f64, width: u32) -> String {
    let scale = if width > 0 { format!(",scale={width}:-1:flags=lanczos") } else { String::new() };
    format!(
        "[0:v]fps={}{scale},split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle",
        ff_time(fps)
    )
}

/// Evenly spaced timestamps (centre of N equal slices).
pub fn thumb_times(duration: f64, n: u32) -> Vec<f64> {
    (0..n).map(|i| duration * (i as f64 + 0.5) / n as f64).collect()
}

/// Grid shape for N thumbnails with a preferred column count.
pub fn grid(n: u32, cols: u32) -> (u32, u32) {
    let cols = cols.clamp(1, n.max(1));
    (cols, n.div_ceil(cols))
}

/// Full argument list for a contact sheet: one fast-seeked input per frame, tiled together.
pub fn thumbs_args(input: &str, output: &str, duration: f64, n: u32, cols: u32, width: u32) -> Vec<String> {
    let mut a = Vec::new();
    for t in thumb_times(duration, n) {
        a.extend(s(&["-ss", &ff_time(t), "-i", input]));
    }
    let (c, r) = grid(n, cols);
    let mut f = String::new();
    for i in 0..n {
        f.push_str(&format!("[{i}:v]trim=end_frame=1,scale={width}:-2,setsar=1,format=rgb24[t{i}];"));
    }
    for i in 0..n {
        f.push_str(&format!("[t{i}]"));
    }
    f.push_str(&format!("concat=n={n}:v=1:a=0,tile={c}x{r}:padding=6:margin=6:color=0x202020[out]"));
    a.extend(s(&["-filter_complex", &f, "-map", "[out]", "-frames:v", "1", "-update", "1", output]));
    a
}

/// Filter graph cutting `spans` out of input 0 and joining them, in order.
pub fn segments_filter(spans: &[Span], video: bool, audio: bool) -> String {
    let mut f = String::new();
    let mut pads = String::new();
    for (i, sp) in spans.iter().enumerate() {
        let (a, b) = (ff_time(sp.start), ff_time(sp.end));
        if video {
            f.push_str(&format!("[0:v]trim=start={a}:end={b},setpts=PTS-STARTPTS[v{i}];"));
            pads.push_str(&format!("[v{i}]"));
        }
        if audio {
            f.push_str(&format!("[0:a]atrim=start={a}:end={b},asetpts=PTS-STARTPTS[a{i}];"));
            pads.push_str(&format!("[a{i}]"));
        }
    }
    let outs = format!("{}{}", if video { "[v]" } else { "" }, if audio { "[a]" } else { "" });
    f.push_str(&format!("{pads}concat=n={}:v={}:a={}{outs}", spans.len(), video as u8, audio as u8));
    f
}

/// Concat-demuxer list that copies `spans` of one file without re-encoding.
pub fn concat_list_with_points(input: &str, spans: &[Span]) -> String {
    let mut s = String::from("ffconcat version 1.0\n");
    for sp in spans {
        s.push_str(&format!(
            "file {}\ninpoint {}\noutpoint {}\n",
            concat_quote(input),
            ff_time(sp.start),
            ff_time(sp.end)
        ));
    }
    s
}

/// Quote a path for an ffconcat file.
pub fn concat_quote(path: &str) -> String {
    format!("'{}'", path.replace('\'', "'\\''"))
}

/// Parse "ffmpeg version 6.1.1-3ubuntu5" → 6. Unknown builds (git snapshots) count as new.
pub fn major_version(version_output: &str) -> u32 {
    version_output
        .split_whitespace()
        .nth(2)
        .and_then(|v| v.trim_start_matches('n').split(['.', '-']).next()?.parse().ok())
        .unwrap_or(99)
}

/// The flag for reading a filter graph from a file (renamed in ffmpeg 7).
pub fn filter_script_flag(major: u32) -> &'static str {
    if major >= 7 { "-/filter_complex" } else { "-filter_complex_script" }
}

/// Render arguments as a copy-pasteable shell command line.
pub fn shell_line(program: &str, args: &[String]) -> String {
    std::iter::once(program.to_string())
        .chain(args.iter().cloned())
        .map(|a| quote_arg(&a))
        .collect::<Vec<_>>()
        .join(" ")
}

fn quote_arg(a: &str) -> String {
    let safe = !a.is_empty()
        && a.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=,+@%".contains(c));
    if safe {
        a.to_string()
    } else if cfg!(windows) {
        format!("\"{}\"", a.replace('"', "\\\""))
    } else {
        format!("'{}'", a.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn x264() -> Encoders {
        Encoders { video: "libx264".into() }
    }

    #[test]
    fn detects_encoders() {
        let list = " V....D libx264              libx264 H.264\n A....D aac   AAC\n";
        assert_eq!(Encoders::from_list(list).video, "libx264");
        assert_eq!(Encoders::from_list(" V.S... mpeg4  MPEG-4").video, "mpeg4");
    }

    #[test]
    fn builds_trim_commands() {
        let a = trim_args("in.mp4", "out.mp4", 65.5, Some(10.0), false, &x264());
        assert_eq!(
            a.join(" "),
            "-ss 65.5 -i in.mp4 -t 10 -map 0:v? -map 0:a? -c copy -avoid_negative_ts make_zero out.mp4"
        );
        let p = trim_args("in.mp4", "out.mp4", 0.0, None, true, &x264());
        assert!(p.join(" ").contains("-c:v libx264 -preset medium -crf 20"));
        assert!(!p.contains(&"-t".to_string()));
    }

    #[test]
    fn builds_filters() {
        assert_eq!(
            gif_filter(12.0, 480),
            "[0:v]fps=12,scale=480:-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle"
        );
        let spans = [Span { start: 0.0, end: 1.5 }, Span { start: 3.0, end: 4.0 }];
        assert_eq!(
            segments_filter(&spans, true, true),
            "[0:v]trim=start=0:end=1.5,setpts=PTS-STARTPTS[v0];[0:a]atrim=start=0:end=1.5,asetpts=PTS-STARTPTS[a0];\
[0:v]trim=start=3:end=4,setpts=PTS-STARTPTS[v1];[0:a]atrim=start=3:end=4,asetpts=PTS-STARTPTS[a1];\
[v0][a0][v1][a1]concat=n=2:v=1:a=1[v][a]"
        );
        assert!(segments_filter(&spans, false, true).ends_with("concat=n=2:v=0:a=1[a]"));
    }

    #[test]
    fn thumbs_layout() {
        assert_eq!(thumb_times(10.0, 4), vec![1.25, 3.75, 6.25, 8.75]);
        assert_eq!(grid(10, 4), (4, 3));
        assert_eq!(grid(2, 4), (2, 1));
        let a = thumbs_args("v.mp4", "s.jpg", 10.0, 4, 2, 320);
        assert_eq!(a.iter().filter(|x| *x == "-i").count(), 4);
        assert!(a.iter().any(|x| x.contains("tile=2x2")));
    }

    #[test]
    fn concat_list_and_quoting() {
        let l = concat_list_with_points("it's.mp4", &[Span { start: 1.0, end: 2.5 }]);
        assert_eq!(l, "ffconcat version 1.0\nfile 'it'\\''s.mp4'\ninpoint 1\noutpoint 2.5\n");
        assert_eq!(major_version("ffmpeg version 6.1.1-3ubuntu5 Copyright"), 6);
        assert_eq!(major_version("ffmpeg version n7.0.2 Copyright"), 7);
        assert_eq!(major_version("ffmpeg version N-112233-gabc"), 99);
        assert_eq!(filter_script_flag(6), "-filter_complex_script");
        if !cfg!(windows) {
            assert_eq!(shell_line("ffmpeg", &s(&["-i", "my file.mp4"])), "ffmpeg -i 'my file.mp4'");
        }
    }
}
