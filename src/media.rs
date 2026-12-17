//! Media information parsed from `ffprobe -print_format json -show_format -show_streams`.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoInfo {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub fps_raw: String,
    pub pix_fmt: String,
    pub bitrate: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioInfo {
    pub codec: String,
    pub sample_rate: u32,
    pub channels: u32,
    pub bitrate: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaInfo {
    pub format: String,
    pub duration: f64,
    pub size: Option<u64>,
    pub bitrate: Option<u64>,
    pub video: Option<VideoInfo>,
    pub audio: Option<AudioInfo>,
}

fn num<T: std::str::FromStr>(v: &Value) -> Option<T> {
    match v {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.to_string().parse().ok(),
        _ => None,
    }
}

/// Parse a frame rate like `30000/1001` or `25`.
pub fn parse_rate(s: &str) -> Option<f64> {
    if let Some((a, b)) = s.split_once('/') {
        let a: f64 = a.trim().parse().ok()?;
        let b: f64 = b.trim().parse().ok()?;
        if b == 0.0 { None } else { Some(a / b) }
    } else {
        s.trim().parse().ok()
    }
}

pub fn parse_probe_json(text: &str) -> Result<MediaInfo, String> {
    let root: Value = serde_json::from_str(text).map_err(|e| format!("bad ffprobe output: {e}"))?;
    let format = &root["format"];
    let streams = root["streams"].as_array().cloned().unwrap_or_default();
    let mut duration: f64 = num(&format["duration"]).unwrap_or(0.0);
    let mut video = None;
    let mut audio = None;
    for st in &streams {
        let kind = st["codec_type"].as_str().unwrap_or("");
        // Skip cover art and other attached pictures.
        if st["disposition"]["attached_pic"].as_i64() == Some(1) {
            continue;
        }
        if duration <= 0.0 {
            duration = num(&st["duration"]).unwrap_or(0.0);
        }
        match kind {
            "video" if video.is_none() => {
                let fps_raw = st["avg_frame_rate"]
                    .as_str()
                    .filter(|r| parse_rate(r).unwrap_or(0.0) > 0.0)
                    .or_else(|| st["r_frame_rate"].as_str())
                    .unwrap_or("0/0")
                    .to_string();
                video = Some(VideoInfo {
                    codec: st["codec_name"].as_str().unwrap_or("?").into(),
                    width: num(&st["width"]).unwrap_or(0),
                    height: num(&st["height"]).unwrap_or(0),
                    fps: parse_rate(&fps_raw).unwrap_or(0.0),
                    fps_raw,
                    pix_fmt: st["pix_fmt"].as_str().unwrap_or("?").into(),
                    bitrate: num(&st["bit_rate"]),
                });
            }
            "audio" if audio.is_none() => {
                audio = Some(AudioInfo {
                    codec: st["codec_name"].as_str().unwrap_or("?").into(),
                    sample_rate: num(&st["sample_rate"]).unwrap_or(0),
                    channels: num(&st["channels"]).unwrap_or(0),
                    bitrate: num(&st["bit_rate"]),
                });
            }
            _ => {}
        }
    }
    if video.is_none() && audio.is_none() {
        return Err("no audio or video streams found".into());
    }
    Ok(MediaInfo {
        format: format["format_name"].as_str().unwrap_or("?").into(),
        duration,
        size: num(&format["size"]),
        bitrate: num(&format["bit_rate"]),
        video,
        audio,
    })
}

/// Can these files be joined with the lossless concat demuxer?
/// Returns `Err(reason)` describing the first mismatch.
pub fn concat_compatible(files: &[MediaInfo]) -> Result<(), String> {
    let first = files.first().ok_or("no inputs")?;
    for (i, f) in files.iter().enumerate().skip(1) {
        let n = i + 1;
        match (&first.video, &f.video) {
            (Some(a), Some(b)) => {
                if a.codec != b.codec {
                    return Err(format!("file {n} video codec {} != {}", b.codec, a.codec));
                }
                if (a.width, a.height) != (b.width, b.height) {
                    return Err(format!("file {n} is {}x{}, first is {}x{}", b.width, b.height, a.width, a.height));
                }
                if a.pix_fmt != b.pix_fmt {
                    return Err(format!("file {n} pixel format {} != {}", b.pix_fmt, a.pix_fmt));
                }
                if (a.fps - b.fps).abs() > 0.01 {
                    return Err(format!("file {n} frame rate {:.3} != {:.3}", b.fps, a.fps));
                }
            }
            (None, None) => {}
            _ => return Err(format!("file {n} differs in having a video stream")),
        }
        match (&first.audio, &f.audio) {
            (Some(a), Some(b)) => {
                if a.codec != b.codec || a.sample_rate != b.sample_rate || a.channels != b.channels {
                    return Err(format!(
                        "file {n} audio {} {}Hz {}ch != {} {}Hz {}ch",
                        b.codec, b.sample_rate, b.channels, a.codec, a.sample_rate, a.channels
                    ));
                }
            }
            (None, None) => {}
            _ => return Err(format!("file {n} differs in having an audio stream")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const SAMPLE: &str = r#"{
      "streams": [
        {"codec_type":"video","codec_name":"h264","width":1280,"height":720,
         "pix_fmt":"yuv420p","avg_frame_rate":"30000/1001","r_frame_rate":"30000/1001","bit_rate":"900000"},
        {"codec_type":"audio","codec_name":"aac","sample_rate":"48000","channels":2,"bit_rate":"128000"}
      ],
      "format": {"format_name":"mov,mp4","duration":"10.010000","size":"1250000","bit_rate":"999000"}
    }"#;

    #[test]
    fn parses_ffprobe_json() {
        let m = parse_probe_json(SAMPLE).unwrap();
        assert!((m.duration - 10.01).abs() < 1e-9);
        let v = m.video.as_ref().unwrap();
        assert_eq!((v.width, v.height), (1280, 720));
        assert!((v.fps - 29.97).abs() < 0.01);
        assert_eq!(v.bitrate, Some(900_000));
        let a = m.audio.as_ref().unwrap();
        assert_eq!((a.sample_rate, a.channels), (48000, 2));
        assert_eq!(m.size, Some(1_250_000));
    }

    #[test]
    fn concat_compatibility() {
        let a = parse_probe_json(SAMPLE).unwrap();
        let mut b = a.clone();
        assert!(concat_compatible(&[a.clone(), b.clone()]).is_ok());
        b.video.as_mut().unwrap().width = 640;
        let err = concat_compatible(&[a.clone(), b]).unwrap_err();
        assert!(err.contains("640x720"), "{err}");
        let mut c = a.clone();
        c.audio = None;
        assert!(concat_compatible(&[a, c]).is_err());
    }

    #[test]
    fn rejects_empty_probe() {
        assert!(parse_probe_json(r#"{"streams":[],"format":{}}"#).is_err());
        assert_eq!(parse_rate("25/0"), None);
        assert_eq!(parse_rate("25"), Some(25.0));
    }
}
