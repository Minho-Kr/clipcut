//! Parsing `silencedetect` output and turning silences into kept segments.

/// A time range in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub start: f64,
    pub end: f64,
}

impl Span {
    pub fn len(&self) -> f64 {
        self.end - self.start
    }
    pub fn is_empty(&self) -> bool {
        self.len() <= 0.0
    }
}

fn value_after(line: &str, key: &str) -> Option<f64> {
    let rest = &line[line.find(key)? + key.len()..];
    rest.split_whitespace().next()?.trim_end_matches('|').parse().ok()
}

/// Extract silent spans from ffmpeg's stderr. A trailing `silence_start` with no end
/// runs to `total` (silence until the end of the file).
pub fn parse_silencedetect(log: &str, total: f64) -> Vec<Span> {
    let mut out = Vec::new();
    let mut open: Option<f64> = None;
    for line in log.lines() {
        if !line.contains("silencedetect") {
            continue;
        }
        if let Some(s) = value_after(line, "silence_start:") {
            open = Some(s.max(0.0));
        } else if let Some(e) = value_after(line, "silence_end:") {
            let start = open.take().unwrap_or(0.0);
            out.push(Span { start, end: e });
        }
    }
    if let Some(start) = open.filter(|&s| total > s) {
        out.push(Span { start, end: total });
    }
    out
}

/// Turn silences into the segments to keep.
/// `pad` seconds of silence are kept next to each sound so cuts don't clip words;
/// kept pieces shorter than `min_keep` are dropped.
pub fn keep_segments(silences: &[Span], total: f64, pad: f64, min_keep: f64) -> Vec<Span> {
    const EPS: f64 = 0.001;
    let mut cuts: Vec<Span> = silences
        .iter()
        .filter_map(|s| {
            let start = if s.start <= EPS { 0.0 } else { s.start + pad };
            let end = if s.end >= total - EPS { total } else { s.end - pad };
            let c = Span { start: start.max(0.0), end: end.min(total) };
            (c.len() > EPS).then_some(c)
        })
        .collect();
    cuts.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut kept = Vec::new();
    let mut pos = 0.0;
    for c in &cuts {
        if c.start > pos {
            kept.push(Span { start: pos, end: c.start });
        }
        pos = pos.max(c.end);
    }
    if total > pos {
        kept.push(Span { start: pos, end: total });
    }
    kept.retain(|k| k.len() >= min_keep);
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
[silencedetect @ 0x55d0c] silence_start: 2.00375
[silencedetect @ 0x55d0c] silence_end: 4.0125 | silence_duration: 2.00875
frame=  300 fps=0.0 q=-0.0 size=N/A time=00:00:10.00
[silencedetect @ 0x55d0c] silence_start: -0.002
[silencedetect @ 0x55d0c] silence_end: 0.5 | silence_duration: 0.502
[silencedetect @ 0x55d0c] silence_start: 8.5
";

    #[test]
    fn parses_log_including_open_silence() {
        let s = parse_silencedetect(LOG, 10.0);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0], Span { start: 2.00375, end: 4.0125 });
        assert_eq!(s[1], Span { start: 0.0, end: 0.5 });
        assert_eq!(s[2], Span { start: 8.5, end: 10.0 });
    }

    #[test]
    fn computes_kept_segments_with_padding() {
        let silences = vec![
            Span { start: 0.0, end: 1.0 },
            Span { start: 3.0, end: 5.0 },
            Span { start: 9.0, end: 10.0 },
        ];
        let kept = keep_segments(&silences, 10.0, 0.25, 0.1);
        assert_eq!(kept, vec![Span { start: 0.75, end: 3.25 }, Span { start: 4.75, end: 9.25 }]);
    }

    #[test]
    fn short_silences_and_tiny_pieces() {
        // Silence shorter than 2*pad is not cut at all.
        let kept = keep_segments(&[Span { start: 4.0, end: 4.3 }], 10.0, 0.2, 0.1);
        assert_eq!(kept, vec![Span { start: 0.0, end: 10.0 }]);
        // A 0.05 s blip between two silences is dropped.
        let s = [Span { start: 1.0, end: 5.0 }, Span { start: 5.05, end: 9.0 }];
        let kept = keep_segments(&s, 10.0, 0.0, 0.1);
        assert_eq!(kept, vec![Span { start: 0.0, end: 1.0 }, Span { start: 9.0, end: 10.0 }]);
        // All silent: nothing kept.
        assert!(keep_segments(&[Span { start: 0.0, end: 10.0 }], 10.0, 0.2, 0.1).is_empty());
    }
}
