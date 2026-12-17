//! Bitrate math for hitting a target file size.

/// Fraction of the target reserved for container overhead and rate-control error.
pub const OVERHEAD_FRACTION: f64 = 0.04;
/// Fixed bytes reserved for headers/index.
pub const OVERHEAD_BYTES: f64 = 24_000.0;
/// Lowest video bitrate we are willing to produce.
pub const MIN_VIDEO_KBPS: f64 = 40.0;
/// Bits per pixel per frame that still looks acceptable with H.264.
pub const TARGET_BPP: f64 = 0.05;

const AUDIO_STEPS: [u32; 7] = [32, 48, 64, 96, 128, 160, 192];

#[derive(Debug, Clone, PartialEq)]
pub struct FitPlan {
    pub video_kbps: u32,
    pub audio_kbps: u32,
}

/// Named size presets (decimal megabytes).
pub fn preset_bytes(name: &str) -> Option<u64> {
    match name.to_ascii_lowercase().as_str() {
        "discord" => Some(10_000_000),
        "email" | "mail" | "gmail" => Some(25_000_000),
        "kakao" | "kakaotalk" => Some(300_000_000),
        _ => None,
    }
}

/// Usable media bits per second for a target size and duration.
pub fn budget_kbps(target_bytes: u64, duration: f64) -> f64 {
    let usable = target_bytes as f64 * (1.0 - OVERHEAD_FRACTION) - OVERHEAD_BYTES;
    (usable.max(0.0) * 8.0) / duration / 1000.0
}

/// Split the size budget between audio and video.
pub fn plan(target_bytes: u64, duration: f64, has_audio: bool, audio_pref_kbps: u32) -> Result<FitPlan, String> {
    if duration <= 0.0 {
        return Err("cannot fit a file with unknown or zero duration".into());
    }
    let total = budget_kbps(target_bytes, duration);
    let audio_kbps = if has_audio {
        // Audio gets at most ~20% of the budget, snapped down to a standard step.
        let cap = (total * 0.2).min(audio_pref_kbps as f64);
        AUDIO_STEPS.iter().rev().copied().find(|&s| s as f64 <= cap).unwrap_or(AUDIO_STEPS[0])
    } else {
        0
    };
    let video = total - audio_kbps as f64;
    if video < MIN_VIDEO_KBPS {
        let need = min_bytes(duration, audio_kbps);
        return Err(format!(
            "{} is too small for {:.1}s of video; you need at least about {:.1} MB (or trim the clip)",
            crate::timefmt::human_size(target_bytes),
            duration,
            need as f64 / 1e6
        ));
    }
    Ok(FitPlan { video_kbps: video.floor() as u32, audio_kbps })
}

/// Smallest target size that `plan` would accept.
pub fn min_bytes(duration: f64, audio_kbps: u32) -> u64 {
    let bits = (MIN_VIDEO_KBPS + audio_kbps as f64) * 1000.0 * duration;
    ((bits / 8.0 + OVERHEAD_BYTES) / (1.0 - OVERHEAD_FRACTION)).ceil() as u64
}

/// Pick an output height so that the bitrate still gives enough bits per pixel.
/// Returns `None` when the source resolution is fine.
pub fn pick_height(video_kbps: u32, width: u32, height: u32, fps: f64) -> Option<u32> {
    if width == 0 || height == 0 {
        return None;
    }
    let fps = if fps > 0.0 { fps } else { 30.0 };
    let bpp = |h: u32| {
        let w = width as f64 * h as f64 / height as f64;
        video_kbps as f64 * 1000.0 / (w * h as f64 * fps)
    };
    if bpp(height) >= TARGET_BPP {
        return None;
    }
    let candidates = [1080u32, 720, 540, 480, 360, 240, 144];
    let fits = candidates.iter().copied().filter(|&h| h < height).find(|&h| bpp(h) >= TARGET_BPP);
    Some(fits.unwrap_or(candidates[candidates.len() - 1].min(height)))
}

/// After an attempt came out at `actual` bytes for a `target`, choose a lower video bitrate.
pub fn retry_kbps(plan: &FitPlan, target: u64, actual: u64, duration: f64) -> u32 {
    let over_kbps = (actual.saturating_sub(target) as f64 * 8.0) / duration / 1000.0;
    let by_diff = plan.video_kbps as f64 - over_kbps * 1.15;
    let by_ratio = plan.video_kbps as f64 * (target as f64 / actual as f64) * 0.95;
    by_diff.min(by_ratio).max(MIN_VIDEO_KBPS / 2.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_fits_within_target() {
        let p = plan(10_000_000, 60.0, true, 128).unwrap();
        assert_eq!(p.audio_kbps, 128);
        // Total planned bits must not exceed the target.
        let bytes = (p.video_kbps + p.audio_kbps) as f64 * 1000.0 * 60.0 / 8.0;
        assert!(bytes < 10_000_000.0 * 0.97, "{bytes}");
        assert!(p.video_kbps > 1000, "{p:?}");
    }

    #[test]
    fn plan_shrinks_audio_for_small_budgets() {
        // 2 MB for 60 s → ~250 kbps total, so audio must drop below 128.
        let p = plan(2_000_000, 60.0, true, 128).unwrap();
        assert!(p.audio_kbps <= 48, "{p:?}");
        let silent = plan(2_000_000, 60.0, false, 128).unwrap();
        assert_eq!(silent.audio_kbps, 0);
        assert!(silent.video_kbps > p.video_kbps);
    }

    #[test]
    fn plan_rejects_impossible_targets() {
        let err = plan(200_000, 600.0, true, 128).unwrap_err();
        assert!(err.contains("at least"), "{err}");
        assert!(plan(10_000_000, 0.0, true, 128).is_err());
        assert!(min_bytes(600.0, 32) > 200_000);
    }

    #[test]
    fn picks_lower_resolution_when_starved() {
        assert_eq!(pick_height(8000, 1920, 1080, 30.0), None);
        assert_eq!(pick_height(2000, 1920, 1080, 30.0), Some(720));
        assert_eq!(pick_height(1300, 1920, 1080, 30.0), Some(540));
        assert_eq!(pick_height(300, 1920, 1080, 30.0), Some(240));
        assert_eq!(pick_height(10, 1920, 1080, 30.0), Some(144));
    }

    #[test]
    fn retry_lowers_bitrate() {
        let p = FitPlan { video_kbps: 1000, audio_kbps: 128 };
        let r = retry_kbps(&p, 10_000_000, 11_000_000, 60.0);
        assert!(r < 870, "{r}");
        assert!(r > 500, "{r}");
        assert_eq!(preset_bytes("Discord"), Some(10_000_000));
        assert_eq!(preset_bytes("nope"), None);
    }
}
