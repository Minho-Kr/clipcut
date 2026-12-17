//! Edit decision lists: one `start-end [label]` per line.
//!
//! ```text
//! # comments start with '#', '//' or ';'
//! 0:05-0:12   Intro
//! 1:30+20s    Demo (start + duration)
//! 2:40-end    Outro (to the end of the file)
//! ```

use crate::silence::Span;
use crate::timefmt::parse_time;

#[derive(Debug, Clone, PartialEq)]
pub struct EdlEntry {
    pub start: f64,
    pub end: EdlEnd,
    pub label: Option<String>,
    pub line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EdlEnd {
    At(f64),
    Duration(f64),
    ToEnd,
}

pub fn parse_edl(text: &str) -> Result<Vec<EdlEntry>, String> {
    let mut out = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") || line.starts_with(';') {
            continue;
        }
        let err = |m: String| format!("line {line_no}: {m}  ({line})");
        let sep = line
            .find(['-', '+', '–'])
            .ok_or_else(|| err("expected 'start-end' or 'start+duration'".into()))?;
        let sep_char = line[sep..].chars().next().unwrap();
        let start = parse_time(&line[..sep]).map_err(err)?;
        let rest = line[sep + sep_char.len_utf8()..].trim_start();
        let (token, after) = match rest.find(char::is_whitespace) {
            Some(i) => (&rest[..i], rest[i..].trim()),
            None => (rest, ""),
        };
        let (end, label) = if sep_char == '+' {
            let d = parse_time(token).map_err(err)?;
            (EdlEnd::Duration(d), after)
        } else if token.is_empty() || token.eq_ignore_ascii_case("end") {
            (EdlEnd::ToEnd, after)
        } else if let Ok(t) = parse_time(token) {
            (EdlEnd::At(t), after)
        } else if token.starts_with(|c: char| c.is_ascii_digit()) {
            return Err(err(format!("invalid end time '{token}'")));
        } else {
            // "1:00- Outro": open end, the token belongs to the label.
            (EdlEnd::ToEnd, rest.trim())
        };
        let label = (!label.is_empty()).then(|| label.to_string());
        out.push(EdlEntry { start, end, label, line: line_no });
    }
    if out.is_empty() {
        return Err("the EDL has no segments".into());
    }
    Ok(out)
}

/// Resolve open ends against the input duration and validate every segment.
pub fn resolve(entries: &[EdlEntry], duration: f64) -> Result<Vec<Span>, String> {
    entries
        .iter()
        .map(|e| {
            let end = match e.end {
                EdlEnd::At(t) => t,
                EdlEnd::Duration(d) => e.start + d,
                EdlEnd::ToEnd => duration,
            };
            let end = if duration > 0.0 { end.min(duration) } else { end };
            if duration > 0.0 && e.start >= duration {
                return Err(format!("line {}: starts after the end of the video", e.line));
            }
            if end <= e.start {
                return Err(format!("line {}: end must be after start", e.line));
            }
            Ok(Span { start: e.start, end })
        })
        .collect()
}

fn escape_meta(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if matches!(c, '=' | ';' | '#' | '\\' | '\n') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// FFMETADATA chapters for the joined output: one chapter per segment, placed on the
/// output timeline. Segments without a label are named "Part N".
pub fn chapters_ffmetadata(spans: &[Span], labels: &[Option<String>]) -> String {
    let mut s = String::from(";FFMETADATA1\n");
    let mut pos = 0.0_f64;
    for (i, sp) in spans.iter().enumerate() {
        let start_ms = (pos * 1000.0).round() as u64;
        pos += sp.len();
        let end_ms = (pos * 1000.0).round() as u64;
        let title = labels.get(i).cloned().flatten().unwrap_or_else(|| format!("Part {}", i + 1));
        s.push_str(&format!(
            "\n[CHAPTER]\nTIMEBASE=1/1000\nSTART={start_ms}\nEND={end_ms}\ntitle={}\n",
            escape_meta(&title)
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_entries_comments_and_labels() {
        let text = "# my cuts\n\n0:05-0:12 Intro scene\n// skip\n1:30 + 20s Demo\n2:40-end\n3:00- Outro - final\n4-5\n";
        let e = parse_edl(text).unwrap();
        assert_eq!(e.len(), 5);
        assert_eq!(e[0].start, 5.0);
        assert_eq!(e[0].end, EdlEnd::At(12.0));
        assert_eq!(e[0].label.as_deref(), Some("Intro scene"));
        assert_eq!(e[1].end, EdlEnd::Duration(20.0));
        assert_eq!(e[1].label.as_deref(), Some("Demo"));
        assert_eq!(e[2].end, EdlEnd::ToEnd);
        assert_eq!(e[2].label, None);
        assert_eq!(e[3].end, EdlEnd::ToEnd);
        assert_eq!(e[3].label.as_deref(), Some("Outro - final"));
        assert_eq!(e[4].end, EdlEnd::At(5.0));
        assert_eq!(e[4].line, 8);
    }

    #[test]
    fn reports_errors_with_line_numbers() {
        let err = parse_edl("0:01-0:02\nnonsense\n").unwrap_err();
        assert!(err.starts_with("line 2"), "{err}");
        let err = parse_edl("0:01-0:1O typo\n").unwrap_err();
        assert!(err.contains("invalid end time"), "{err}");
        assert!(parse_edl("# only comments\n").is_err());
        let e = parse_edl("0:10-0:05\n").unwrap();
        assert!(resolve(&e, 60.0).unwrap_err().contains("end must be after start"));
        let e = parse_edl("2:00-2:10\n").unwrap();
        assert!(resolve(&e, 60.0).is_err());
    }

    #[test]
    fn resolves_and_writes_chapters() {
        let e = parse_edl("0-2 A=b\n5-end\n").unwrap();
        let spans = resolve(&e, 8.5).unwrap();
        assert_eq!(spans, vec![Span { start: 0.0, end: 2.0 }, Span { start: 5.0, end: 8.5 }]);
        let labels: Vec<_> = e.iter().map(|x| x.label.clone()).collect();
        let meta = chapters_ffmetadata(&spans, &labels);
        assert!(meta.starts_with(";FFMETADATA1\n"));
        assert!(meta.contains("START=0\nEND=2000\ntitle=A\\=b\n"), "{meta}");
        assert!(meta.contains("START=2000\nEND=5500\ntitle=Part 2\n"), "{meta}");
    }
}
