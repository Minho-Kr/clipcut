//! clipcut core logic: time parsing, probing, bitrate math, silence and EDL handling,
//! and ffmpeg command building. The binary in `main.rs` runs the commands.

pub mod edl;
pub mod ffcmd;
pub mod fit;
pub mod media;
pub mod silence;
pub mod timefmt;
