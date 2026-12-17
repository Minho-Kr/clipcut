use anyhow::{anyhow, bail, Context, Result};
use clap::{Parser, Subcommand};
use clipcut::edl;
use clipcut::ffcmd::{self, s, Encoders};
use clipcut::fit;
use clipcut::media::{self, MediaInfo};
use clipcut::silence::{self, Span};
use clipcut::timefmt::{ff_time, human_size, human_time, parse_size, parse_time};
use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Parser)]
#[command(name = "clipcut", version, about = "Quick, friendly video edits on top of your ffmpeg")]
struct Cli {
    /// Path to the ffmpeg binary (default: search PATH or $CLIPCUT_FFMPEG)
    #[arg(long, global = true, value_name = "PATH")]
    ffmpeg: Option<PathBuf>,
    /// Path to the ffprobe binary (default: next to ffmpeg, then PATH)
    #[arg(long, global = true, value_name = "PATH")]
    ffprobe: Option<PathBuf>,
    /// Print every ffmpeg/ffprobe command before running it
    #[arg(long, global = true)]
    show_cmd: bool,
    /// Overwrite output files that already exist
    #[arg(short = 'y', long, global = true)]
    overwrite: bool,
    /// Hide ffmpeg's progress line
    #[arg(short, long, global = true)]
    quiet: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(clap::Args, Clone)]
struct Range {
    /// Start time (e.g. 90, 90s, 1:05, 00:01:05.5, 1m30s)
    #[arg(short, long)]
    start: Option<String>,
    /// End time
    #[arg(short, long, conflicts_with = "duration")]
    end: Option<String>,
    /// Length instead of an end time
    #[arg(short, long)]
    duration: Option<String>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show duration, resolution, fps, codecs and bitrate
    Info {
        input: PathBuf,
        /// Print ffprobe's raw JSON
        #[arg(long)]
        json: bool,
    },
    /// Cut a part out (lossless stream copy by default)
    Trim {
        input: PathBuf,
        #[command(flatten)]
        range: Range,
        /// Re-encode for frame-accurate cuts (copy mode snaps to keyframes)
        #[arg(long)]
        precise: bool,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Join clips; lossless when they match, otherwise re-encoded to a common format
    Concat {
        #[arg(required = true, num_args = 2..)]
        inputs: Vec<PathBuf>,
        #[arg(short, long)]
        output: PathBuf,
        /// Always re-encode, even if lossless joining is possible
        #[arg(long)]
        reencode: bool,
    },
    /// Make a good-looking GIF (palette generated from the clip)
    Gif {
        input: PathBuf,
        #[command(flatten)]
        range: Range,
        #[arg(long, default_value_t = 12.0)]
        fps: f64,
        /// Output width in pixels (0 = keep)
        #[arg(long, default_value_t = 480)]
        width: u32,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Contact sheet of N evenly spaced frames
    Thumbs {
        input: PathBuf,
        /// Number of frames
        #[arg(short = 'n', long, default_value_t = 12)]
        count: u32,
        #[arg(long, default_value_t = 4)]
        cols: u32,
        /// Width of each thumbnail
        #[arg(long, default_value_t = 320)]
        width: u32,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Extract or remove the audio track
    Audio {
        #[command(subcommand)]
        action: AudioCmd,
    },
    /// Compress to a target file size (two-pass)
    Fit {
        input: PathBuf,
        /// Target size, e.g. 25MB, 8MiB, 500KB (a bare number means MB)
        #[arg(long, required_unless_present = "preset", conflicts_with = "preset")]
        size: Option<String>,
        /// discord (10 MB), email (25 MB), kakao (300 MB)
        #[arg(long)]
        preset: Option<String>,
        /// Preferred audio bitrate in kbps (lowered automatically for tight budgets)
        #[arg(long, default_value_t = 128)]
        audio_kbps: u32,
        /// Never downscale, even when the bitrate is very low
        #[arg(long, conflicts_with = "height")]
        keep_resolution: bool,
        /// Force an output height in pixels
        #[arg(long)]
        height: Option<u32>,
        /// Re-encode even if the input already fits
        #[arg(long)]
        force: bool,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Cut out silent parts automatically
    Silence {
        input: PathBuf,
        /// Loudness below this counts as silence (dB)
        #[arg(long, default_value_t = -30.0, allow_hyphen_values = true)]
        threshold: f64,
        /// Shortest silence to cut
        #[arg(long, default_value = "0.5")]
        min_silence: String,
        /// Silence to keep around each sound so words aren't clipped
        #[arg(long, default_value = "0.15")]
        pad: String,
        /// Only print the segments that would be kept
        #[arg(long)]
        dry_run: bool,
        /// Also write the kept segments as an EDL file (editable, usable with `clipcut edl`)
        #[arg(long, value_name = "FILE")]
        edl_out: Option<PathBuf>,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Cut and join many segments listed in a text file
    Edl {
        input: PathBuf,
        /// Text file with one "start-end [label]" per line
        list: PathBuf,
        /// Add chapter markers named after the labels
        #[arg(long)]
        chapters: bool,
        /// Lossless stream copy (fast; cuts snap to keyframes)
        #[arg(long)]
        copy: bool,
        /// Only print the parsed segments
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum AudioCmd {
    /// Save the audio track (format from the extension: m4a, mp3, wav, flac, opus)
    Extract {
        input: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Remove the audio track (video is copied untouched)
    Mute {
        input: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

struct Ff {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    show_cmd: bool,
    quiet: bool,
    overwrite: bool,
    encoders: OnceCell<Encoders>,
    major: OnceCell<u32>,
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let exe = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(&exe))
        .find(|p| p.is_file())
}

impl Ff {
    fn new(cli: &Cli) -> Result<Self> {
        let ffmpeg = cli
            .ffmpeg
            .clone()
            .or_else(|| std::env::var_os("CLIPCUT_FFMPEG").map(PathBuf::from))
            .or_else(|| find_on_path("ffmpeg"))
            .ok_or_else(|| anyhow!("ffmpeg not found. Install it (https://ffmpeg.org) or pass --ffmpeg PATH"))?;
        if !ffmpeg.is_file() {
            bail!("ffmpeg not found at {}", ffmpeg.display());
        }
        let sibling = ffmpeg.with_file_name(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
        let ffprobe = cli
            .ffprobe
            .clone()
            .or_else(|| sibling.is_file().then_some(sibling))
            .or_else(|| find_on_path("ffprobe"))
            .ok_or_else(|| anyhow!("ffprobe not found (it ships with ffmpeg); pass --ffprobe PATH"))?;
        Ok(Ff {
            ffmpeg,
            ffprobe,
            show_cmd: cli.show_cmd,
            quiet: cli.quiet,
            overwrite: cli.overwrite,
            encoders: OnceCell::new(),
            major: OnceCell::new(),
        })
    }

    fn output_of(&self, prog: &Path, args: &[&str]) -> String {
        Command::new(prog)
            .args(args)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    }

    fn encoders(&self) -> &Encoders {
        self.encoders
            .get_or_init(|| Encoders::from_list(&self.output_of(&self.ffmpeg, &["-hide_banner", "-encoders"])))
    }

    fn filter_flag(&self) -> &'static str {
        let major = *self.major.get_or_init(|| ffcmd::major_version(&self.output_of(&self.ffmpeg, &["-version"])));
        ffcmd::filter_script_flag(major)
    }

    fn show(&self, prog: &Path, args: &[String]) {
        if self.show_cmd {
            eprintln!("$ {}", ffcmd::shell_line(&prog.to_string_lossy(), args));
        }
    }

    fn probe_json(&self, input: &Path) -> Result<String> {
        let args = s(&["-v", "error", "-print_format", "json", "-show_format", "-show_streams"]);
        let mut all = args.clone();
        all.push(input.to_string_lossy().into_owned());
        self.show(&self.ffprobe, &all);
        let out = Command::new(&self.ffprobe).args(&all).output().context("running ffprobe")?;
        if !out.status.success() {
            bail!("ffprobe could not read {}: {}", input.display(), String::from_utf8_lossy(&out.stderr).trim());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn probe(&self, input: &Path) -> Result<MediaInfo> {
        if !input.exists() {
            bail!("{} does not exist", input.display());
        }
        media::parse_probe_json(&self.probe_json(input)?).map_err(|e| anyhow!("{}: {e}", input.display()))
    }

    /// Run ffmpeg with progress shown on the terminal.
    fn run(&self, args: Vec<String>) -> Result<()> {
        let mut all = s(&["-hide_banner", "-loglevel", "error", "-y"]);
        all.push(if self.quiet { "-nostats" } else { "-stats" }.into());
        all.extend(args);
        self.show(&self.ffmpeg, &all);
        let status = Command::new(&self.ffmpeg)
            .args(&all)
            .stdin(Stdio::null())
            .status()
            .context("running ffmpeg")?;
        if !status.success() {
            bail!("ffmpeg failed ({status}). Re-run with --show-cmd to see the exact command.");
        }
        Ok(())
    }

    /// Run ffmpeg and capture its stderr log (used for analysis filters).
    fn run_capture(&self, args: Vec<String>) -> Result<String> {
        let mut all = s(&["-hide_banner", "-nostats", "-loglevel", "info"]);
        all.extend(args);
        self.show(&self.ffmpeg, &all);
        let out = Command::new(&self.ffmpeg)
            .args(&all)
            .stdin(Stdio::null())
            .output()
            .context("running ffmpeg")?;
        let log = String::from_utf8_lossy(&out.stderr).into_owned();
        if !out.status.success() {
            bail!("ffmpeg failed: {}", log.lines().rev().take(3).collect::<Vec<_>>().join(" | "));
        }
        Ok(log)
    }

    /// Time of the last video keyframe at or before `t` (where a stream-copy cut really starts).
    fn keyframe_before(&self, input: &Path, t: f64) -> Option<f64> {
        let interval = format!("{}%{}", ff_time((t - 30.0).max(0.0)), ff_time(t + 0.5));
        let args = s(&[
            "-v", "error", "-select_streams", "v:0", "-skip_frame", "nokey", "-read_intervals", &interval,
            "-show_entries", "frame=pts_time,best_effort_timestamp_time", "-of", "csv=p=0", &p2s(input),
        ]);
        let out = Command::new(&self.ffprobe).args(&args).output().ok()?;
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.split(',').find_map(|v| v.trim().parse::<f64>().ok()))
            .filter(|&k| k <= t + 0.001)
            .reduce(f64::max)
    }

    fn check_output(&self, out: &Path, inputs: &[&Path]) -> Result<()> {
        for i in inputs {
            if same_file(i, out) {
                bail!("output {} would overwrite an input; choose another name", out.display());
            }
        }
        if out.exists() && !self.overwrite {
            bail!("{} already exists (use -y to overwrite)", out.display());
        }
        Ok(())
    }

    /// Filter graph argument; long graphs go through a script file.
    fn filter_args(&self, graph: &str, tmp: &TempDir) -> Result<Vec<String>> {
        if graph.len() < 3000 {
            return Ok(s(&["-filter_complex", graph]));
        }
        let p = tmp.write("graph.txt", graph)?;
        Ok(vec![self.filter_flag().to_string(), p])
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let p = std::env::temp_dir().join(format!("clipcut-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&p)?;
        Ok(TempDir(p))
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
    fn write(&self, name: &str, text: &str) -> Result<String> {
        let p = self.path(name);
        std::fs::write(&p, text)?;
        Ok(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn p2s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn abs(p: &Path) -> String {
    p2s(&std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()))
}

/// `clip.mp4` + `_trim` → `clip_trim.mp4` (or with a different extension).
fn derive_output(input: &Path, given: Option<PathBuf>, suffix: &str, ext: Option<&str>) -> PathBuf {
    if let Some(g) = given {
        return g;
    }
    let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "out".into());
    let ext = ext
        .map(str::to_string)
        .or_else(|| input.extension().map(|e| e.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "mp4".into());
    input.with_file_name(format!("{stem}{suffix}.{ext}"))
}

fn resolve_range(r: &Range, total: f64) -> Result<(f64, Option<f64>)> {
    let start = r.start.as_deref().map(parse_time).transpose().map_err(|e| anyhow!(e))?.unwrap_or(0.0);
    if total > 0.0 && start >= total {
        bail!("start {} is past the end of the video ({})", human_time(start), human_time(total));
    }
    let dur = match (&r.end, &r.duration) {
        (Some(e), _) => {
            let end = parse_time(e).map_err(|e| anyhow!(e))?;
            if end <= start {
                bail!("end ({}) must be after start ({})", human_time(end), human_time(start));
            }
            Some(end - start)
        }
        (None, Some(d)) => Some(parse_time(d).map_err(|e| anyhow!(e))?),
        (None, None) => None,
    };
    Ok((start, dur))
}

fn report(out: &Path, ff: &Ff) {
    let size = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    let dur = ff.probe(out).map(|m| format!(", {}", human_time(m.duration))).unwrap_or_default();
    println!("✔ wrote {} ({}{dur})", out.display(), human_size(size));
}

fn cmd_info(ff: &Ff, input: &Path, json: bool) -> Result<()> {
    if json {
        print!("{}", ff.probe_json(input)?);
        return Ok(());
    }
    let m = ff.probe(input)?;
    println!("File:      {}{}", input.display(), m.size.map(|b| format!(" ({})", human_size(b))).unwrap_or_default());
    println!("Container: {}", m.format);
    println!("Duration:  {} ({:.3} s)", human_time(m.duration), m.duration);
    if let Some(b) = m.bitrate {
        println!("Bitrate:   {:.0} kbps", b as f64 / 1000.0);
    }
    if let Some(v) = &m.video {
        let br = v.bitrate.map(|b| format!(", {:.0} kbps", b as f64 / 1000.0)).unwrap_or_default();
        println!("Video:     {} {}x{} @ {:.3} fps ({}{br})", v.codec, v.width, v.height, v.fps, v.pix_fmt);
    } else {
        println!("Video:     none");
    }
    if let Some(a) = &m.audio {
        let br = a.bitrate.map(|b| format!(", {:.0} kbps", b as f64 / 1000.0)).unwrap_or_default();
        println!("Audio:     {} {} Hz, {} ch{br}", a.codec, a.sample_rate, a.channels);
    } else {
        println!("Audio:     none");
    }
    Ok(())
}

fn cmd_trim(ff: &Ff, input: &Path, range: &Range, precise: bool, output: Option<PathBuf>) -> Result<()> {
    let m = ff.probe(input)?;
    let (start, dur) = resolve_range(range, m.duration)?;
    let out = derive_output(input, output, "_trim", None);
    ff.check_output(&out, &[input])?;
    ff.run(ffcmd::trim_args(&p2s(input), &p2s(&out), start, dur, precise, ff.encoders()))?;
    report(&out, ff);
    if !precise && m.video.is_some() && start > 0.0 {
        match ff.keyframe_before(input, start) {
            Some(k) if start - k > 0.05 => println!(
                "  note: lossless copy starts at the keyframe at {} ({:.2}s before your start); add --precise for an exact cut",
                human_time(k),
                start - k
            ),
            Some(_) => println!("  (your start is on a keyframe, so the lossless cut is exact)"),
            None => println!("  (lossless copy: the cut starts at the nearest keyframe; add --precise for an exact cut)"),
        }
    }
    Ok(())
}

fn cmd_concat(ff: &Ff, inputs: &[PathBuf], out: &Path, reencode: bool) -> Result<()> {
    let infos = inputs.iter().map(|i| ff.probe(i)).collect::<Result<Vec<_>>>()?;
    let refs: Vec<&Path> = inputs.iter().map(|p| p.as_path()).collect();
    ff.check_output(out, &refs)?;
    let tmp = TempDir::new()?;
    let check = media::concat_compatible(&infos);
    if check.is_ok() && !reencode {
        println!("Inputs match: joining losslessly (no re-encode).");
        let mut list = String::from("ffconcat version 1.0\n");
        for i in inputs {
            list.push_str(&format!("file {}\n", ffcmd::concat_quote(&abs(i))));
        }
        let lp = tmp.write("list.txt", &list)?;
        let mut a = s(&["-f", "concat", "-safe", "0", "-i", &lp, "-map", "0:v?", "-map", "0:a?", "-c", "copy"]);
        a.push(p2s(out));
        ff.run(a)?;
        report(out, ff);
        return Ok(());
    }
    if let Err(why) = &check {
        println!("Re-encoding to a common format ({why}).");
    }
    let has_video = infos.iter().any(|m| m.video.is_some());
    let has_audio = infos.iter().any(|m| m.audio.is_some());
    let first_v = infos.iter().find_map(|m| m.video.clone());
    let (w, h, fps) = match &first_v {
        Some(v) => (v.width / 2 * 2, v.height / 2 * 2, if v.fps > 0.0 { v.fps.min(120.0) } else { 30.0 }),
        None => (0, 0, 30.0),
    };
    let fps_s = format!("{fps:.3}");
    let mut args = Vec::new();
    let mut graph = String::new();
    let mut pads = String::new();
    let mut next_input = inputs.len();
    for path in inputs {
        args.extend(s(&["-i", &p2s(path)]));
    }
    for (i, m) in infos.iter().enumerate() {
        let d = ff_time(m.duration);
        if has_video {
            let src = if m.video.is_some() {
                format!("{i}:v")
            } else {
                args.extend(s(&["-f", "lavfi", "-t", &d, "-i", &format!("color=c=black:s={w}x{h}:r={fps_s}")]));
                next_input += 1;
                format!("{}:v", next_input - 1)
            };
            graph.push_str(&format!(
                "[{src}]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={fps_s},format=yuv420p[v{i}];"
            ));
            pads.push_str(&format!("[v{i}]"));
        }
        if has_audio {
            let src = if m.audio.is_some() {
                format!("{i}:a")
            } else {
                args.extend(s(&["-f", "lavfi", "-t", &d, "-i", "anullsrc=r=48000:cl=stereo"]));
                next_input += 1;
                format!("{}:a", next_input - 1)
            };
            graph.push_str(&format!("[{src}]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo[a{i}];"));
            pads.push_str(&format!("[a{i}]"));
        }
    }
    graph.push_str(&format!(
        "{pads}concat=n={}:v={}:a={}{}{}",
        inputs.len(),
        has_video as u8,
        has_audio as u8,
        if has_video { "[v]" } else { "" },
        if has_audio { "[a]" } else { "" }
    ));
    args.extend(ff.filter_args(&graph, &tmp)?);
    if has_video {
        args.extend(s(&["-map", "[v]"]));
        args.extend(ff.encoders().video_quality_args());
    }
    if has_audio {
        args.extend(s(&["-map", "[a]"]));
        args.extend(s(&ffcmd::AUDIO_AAC));
    }
    args.push(p2s(out));
    ff.run(args)?;
    report(out, ff);
    Ok(())
}

fn cmd_gif(ff: &Ff, input: &Path, range: &Range, fps: f64, width: u32, output: Option<PathBuf>) -> Result<()> {
    if fps <= 0.0 || fps > 50.0 {
        bail!("--fps must be between 0 and 50");
    }
    let m = ff.probe(input)?;
    if m.video.is_none() {
        bail!("{} has no video", input.display());
    }
    let (start, dur) = resolve_range(range, m.duration)?;
    let out = derive_output(input, output, "", Some("gif"));
    ff.check_output(&out, &[input])?;
    let mut a = s(&["-ss", &ff_time(start)]);
    if let Some(d) = dur {
        a.extend(s(&["-t", &ff_time(d)]));
    }
    a.extend(s(&["-i", &p2s(input), "-filter_complex", &ffcmd::gif_filter(fps, width), "-loop", "0", &p2s(&out)]));
    ff.run(a)?;
    report(&out, ff);
    Ok(())
}

fn cmd_thumbs(ff: &Ff, input: &Path, n: u32, cols: u32, width: u32, output: Option<PathBuf>) -> Result<()> {
    if !(1..=100).contains(&n) {
        bail!("--count must be between 1 and 100");
    }
    let m = ff.probe(input)?;
    if m.video.is_none() {
        bail!("{} has no video", input.display());
    }
    let out = derive_output(input, output, "_sheet", Some("jpg"));
    ff.check_output(&out, &[input])?;
    ff.run(ffcmd::thumbs_args(&p2s(input), &p2s(&out), m.duration, n, cols, width))?;
    let (c, r) = ffcmd::grid(n, cols);
    println!("✔ wrote {} ({n} frames, {c}x{r} grid)", out.display());
    Ok(())
}

fn audio_codec_for(ext: &str, src_codec: &str) -> Vec<String> {
    let copyable = matches!(
        (ext, src_codec),
        ("m4a" | "aac", "aac") | ("mp3", "mp3") | ("opus" | "ogg", "opus") | ("flac", "flac")
    );
    if copyable {
        return s(&["-c:a", "copy"]);
    }
    match ext {
        "mp3" => s(&["-c:a", "libmp3lame", "-q:a", "2"]),
        "wav" => s(&["-c:a", "pcm_s16le"]),
        "flac" => s(&["-c:a", "flac"]),
        "opus" | "ogg" => s(&["-c:a", "libopus", "-b:a", "128k"]),
        _ => s(&["-c:a", "aac", "-b:a", "192k"]),
    }
}

fn cmd_audio(ff: &Ff, action: AudioCmd) -> Result<()> {
    match action {
        AudioCmd::Extract { input, output } => {
            let m = ff.probe(&input)?;
            let a = m.audio.as_ref().ok_or_else(|| anyhow!("{} has no audio", input.display()))?;
            let default_ext = if a.codec == "mp3" { "mp3" } else { "m4a" };
            let out = derive_output(&input, output, "", Some(default_ext));
            ff.check_output(&out, &[&input])?;
            let ext = out.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            let mut args = s(&["-i", &p2s(&input), "-vn", "-map", "0:a:0"]);
            args.extend(audio_codec_for(&ext, &a.codec));
            args.push(p2s(&out));
            ff.run(args)?;
            report(&out, ff);
        }
        AudioCmd::Mute { input, output } => {
            let m = ff.probe(&input)?;
            if m.video.is_none() {
                bail!("{} has no video to keep", input.display());
            }
            let out = derive_output(&input, output, "_muted", None);
            ff.check_output(&out, &[&input])?;
            ff.run(s(&["-i", &p2s(&input), "-map", "0:v", "-c", "copy", "-an", &p2s(&out)]))?;
            report(&out, ff);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn cmd_fit(
    ff: &Ff,
    input: &Path,
    size: Option<String>,
    preset: Option<String>,
    audio_pref: u32,
    keep_res: bool,
    force_height: Option<u32>,
    force: bool,
    output: Option<PathBuf>,
) -> Result<()> {
    let target = match (&size, &preset) {
        (Some(sz), _) => parse_size(sz).map_err(|e| anyhow!(e))?,
        (None, Some(p)) => fit::preset_bytes(p).ok_or_else(|| anyhow!("unknown preset '{p}' (discord, email, kakao)"))?,
        _ => bail!("give --size or --preset"),
    };
    let m = ff.probe(input)?;
    let v = m.video.clone().ok_or_else(|| anyhow!("{} has no video", input.display()))?;
    let in_size = std::fs::metadata(input)?.len();
    if in_size <= target && !force {
        println!("{} is already {} (≤ {}); nothing to do. Use --force to re-encode anyway.", input.display(), human_size(in_size), human_size(target));
        return Ok(());
    }
    let mut plan = fit::plan(target, m.duration, m.audio.is_some(), audio_pref).map_err(|e| anyhow!(e))?;
    let height = if keep_res {
        None
    } else {
        force_height.or_else(|| fit::pick_height(plan.video_kbps, v.width, v.height, v.fps))
    };
    let out = derive_output(input, output, &format!("_{}MB", ff_time(target as f64 / 1e6)), Some("mp4"));
    ff.check_output(&out, &[input])?;
    println!(
        "Target {} for {}: video {} kbps, audio {} kbps{}",
        human_size(target),
        human_time(m.duration),
        plan.video_kbps,
        plan.audio_kbps,
        height.map(|h| format!(", scaled to {h}p")).unwrap_or_default()
    );
    let tmp = TempDir::new()?;
    let log = tmp.path("pass");
    let enc = ff.encoders().video.clone();
    let common = |kbps: u32| {
        let mut a = s(&["-i", &p2s(input), "-map", "0:v:0"]);
        if let Some(h) = height {
            a.extend(s(&["-vf", &format!("scale=-2:{h}:flags=lanczos")]));
        }
        a.extend(s(&["-c:v", &enc, "-b:v", &format!("{kbps}k"), "-passlogfile", &log]));
        if enc == "libx264" {
            a.extend(s(&["-preset", "medium", "-pix_fmt", "yuv420p"]));
        }
        a
    };
    println!("Pass 1/2 (analysis)…");
    let mut p1 = common(plan.video_kbps);
    p1.extend(s(&["-pass", "1", "-an", "-f", "null", "-"]));
    ff.run(p1)?;
    for attempt in 0..2 {
        println!("Pass 2/2 (encode{})…", if attempt > 0 { ", retry" } else { "" });
        let mut p2 = common(plan.video_kbps);
        p2.extend(s(&["-pass", "2"]));
        if plan.audio_kbps > 0 {
            p2.extend(s(&["-map", "0:a:0", "-c:a", "aac", "-b:a", &format!("{}k", plan.audio_kbps)]));
        }
        p2.extend(s(&["-movflags", "+faststart", &p2s(&out)]));
        ff.run(p2)?;
        let actual = std::fs::metadata(&out)?.len();
        if actual <= target {
            println!(
                "✔ wrote {} ({} of {} target, {:.1}% of the original)",
                out.display(),
                human_size(actual),
                human_size(target),
                actual as f64 * 100.0 / in_size as f64
            );
            return Ok(());
        }
        if attempt == 0 {
            let new = fit::retry_kbps(&plan, target, actual, m.duration);
            println!("Came out at {} (over target); retrying at {new} kbps.", human_size(actual));
            plan.video_kbps = new;
        } else {
            bail!("still {} after a retry; try a smaller --size or --height", human_size(actual));
        }
    }
    Ok(())
}

fn print_segments(spans: &[Span], labels: &[Option<String>], total: f64) {
    let kept: f64 = spans.iter().map(|s| s.len()).sum();
    println!("{} segment(s), {} of {}:", spans.len(), human_time(kept), human_time(total));
    for (i, sp) in spans.iter().enumerate() {
        let label = labels.get(i).cloned().flatten().map(|l| format!("  {l}")).unwrap_or_default();
        println!("  {:>3}  {} → {}  ({:.2}s){label}", i + 1, human_time(sp.start), human_time(sp.end), sp.len());
    }
}

/// Re-encode the given spans of one input into a single output, optionally with chapters.
fn render_spans(ff: &Ff, input: &Path, m: &MediaInfo, spans: &[Span], chapters: Option<String>, out: &Path) -> Result<()> {
    let tmp = TempDir::new()?;
    let (v, a) = (m.video.is_some(), m.audio.is_some());
    let mut args = s(&["-i", &p2s(input)]);
    if let Some(meta) = &chapters {
        args.extend(s(&["-f", "ffmetadata", "-i", &tmp.write("chapters.txt", meta)?]));
    }
    args.extend(ff.filter_args(&ffcmd::segments_filter(spans, v, a), &tmp)?);
    if v {
        args.extend(s(&["-map", "[v]"]));
        args.extend(ff.encoders().video_quality_args());
    }
    if a {
        args.extend(s(&["-map", "[a]"]));
        args.extend(s(&ffcmd::AUDIO_AAC));
    }
    if chapters.is_some() {
        args.extend(s(&["-map_chapters", "1"]));
    }
    args.push(p2s(out));
    ff.run(args)
}

#[allow(clippy::too_many_arguments)]
fn cmd_silence(
    ff: &Ff,
    input: &Path,
    threshold: f64,
    min_silence: &str,
    pad: &str,
    dry_run: bool,
    edl_out: Option<PathBuf>,
    output: Option<PathBuf>,
) -> Result<()> {
    let min_silence = parse_time(min_silence).map_err(|e| anyhow!(e))?;
    let pad = parse_time(pad).map_err(|e| anyhow!(e))?;
    let m = ff.probe(input)?;
    if m.audio.is_none() {
        bail!("{} has no audio track to listen to", input.display());
    }
    println!("Listening for silence below {threshold} dB longer than {min_silence}s…");
    let log = ff.run_capture(s(&[
        "-i",
        &p2s(input),
        "-map",
        "0:a:0",
        "-af",
        &format!("silencedetect=noise={threshold}dB:d={}", ff_time(min_silence)),
        "-f",
        "null",
        "-",
    ]))?;
    let silences = silence::parse_silencedetect(&log, m.duration);
    let kept = silence::keep_segments(&silences, m.duration, pad, 0.1);
    println!("Found {} silent stretch(es).", silences.len());
    if kept.is_empty() {
        bail!("everything is silent at {threshold} dB; try a lower --threshold such as -45");
    }
    print_segments(&kept, &[], m.duration);
    if let Some(p) = &edl_out {
        let mut text = format!("# kept segments of {} (clipcut silence)\n", input.display());
        for sp in &kept {
            text.push_str(&format!("{}-{}\n", human_time(sp.start), human_time(sp.end)));
        }
        std::fs::write(p, text)?;
        println!("✔ wrote EDL {}", p.display());
    }
    if dry_run {
        return Ok(());
    }
    if silences.is_empty() {
        println!("Nothing to cut.");
        return Ok(());
    }
    let out = derive_output(input, output, "_tight", None);
    ff.check_output(&out, &[input])?;
    render_spans(ff, input, &m, &kept, None, &out)?;
    report(&out, ff);
    Ok(())
}

fn cmd_edl(ff: &Ff, input: &Path, list: &Path, chapters: bool, copy: bool, dry_run: bool, output: Option<PathBuf>) -> Result<()> {
    let text = std::fs::read_to_string(list).with_context(|| format!("reading {}", list.display()))?;
    let entries = edl::parse_edl(&text).map_err(|e| anyhow!("{}: {e}", list.display()))?;
    let m = ff.probe(input)?;
    let spans = edl::resolve(&entries, m.duration).map_err(|e| anyhow!("{}: {e}", list.display()))?;
    let labels: Vec<Option<String>> = entries.iter().map(|e| e.label.clone()).collect();
    print_segments(&spans, &labels, m.duration);
    if dry_run {
        return Ok(());
    }
    let out = derive_output(input, output, "_edit", None);
    ff.check_output(&out, &[input])?;
    let meta = chapters.then(|| edl::chapters_ffmetadata(&spans, &labels));
    if copy {
        let tmp = TempDir::new()?;
        let lp = tmp.write("list.txt", &ffcmd::concat_list_with_points(&abs(input), &spans))?;
        let mut args = s(&["-f", "concat", "-safe", "0", "-i", &lp]);
        if let Some(meta) = &meta {
            args.extend(s(&["-f", "ffmetadata", "-i", &tmp.write("chapters.txt", meta)?, "-map_chapters", "1"]));
        }
        args.extend(s(&["-map", "0:v?", "-map", "0:a?", "-c", "copy", "-avoid_negative_ts", "make_zero", &p2s(&out)]));
        ff.run(args)?;
    } else {
        render_spans(ff, input, &m, &spans, meta, &out)?;
    }
    report(&out, ff);
    if chapters {
        println!("  with {} chapter marker(s)", spans.len());
    }
    Ok(())
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = real_main(cli) {
        eprintln!("clipcut: {e:#}");
        std::process::exit(1);
    }
}

fn real_main(cli: Cli) -> Result<()> {
    let ff = Ff::new(&cli)?;
    match cli.cmd {
        Cmd::Info { input, json } => cmd_info(&ff, &input, json),
        Cmd::Trim { input, range, precise, output } => cmd_trim(&ff, &input, &range, precise, output),
        Cmd::Concat { inputs, output, reencode } => cmd_concat(&ff, &inputs, &output, reencode),
        Cmd::Gif { input, range, fps, width, output } => cmd_gif(&ff, &input, &range, fps, width, output),
        Cmd::Thumbs { input, count, cols, width, output } => cmd_thumbs(&ff, &input, count, cols, width, output),
        Cmd::Audio { action } => cmd_audio(&ff, action),
        Cmd::Fit { input, size, preset, audio_kbps, keep_resolution, height, force, output } => {
            cmd_fit(&ff, &input, size, preset, audio_kbps, keep_resolution, height, force, output)
        }
        Cmd::Silence { input, threshold, min_silence, pad, dry_run, edl_out, output } => {
            cmd_silence(&ff, &input, threshold, &min_silence, &pad, dry_run, edl_out, output)
        }
        Cmd::Edl { input, list, chapters, copy, dry_run, output } => {
            cmd_edl(&ff, &input, &list, chapters, copy, dry_run, output)
        }
    }
}
