//! The offline audio capture: a seeded run mixes to the same, non-silent
//! WAV every time.
#![cfg(feature = "audio")]

use std::process::Command;

fn capture(name: &str) -> Vec<u8> {
    let path = std::env::temp_dir().join(format!("audiocap-{}-{name}.wav", std::process::id()));
    let out = Command::new(env!("CARGO_BIN_EXE_audiocap"))
        .args(["--seed", "2", "--seconds", "6", "--out"])
        .arg(&path)
        .output()
        .expect("failed to run audiocap");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let wav = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).ok();
    wav
}

#[test]
fn a_seeded_capture_is_deterministic_and_audible() {
    let a = capture("a");
    assert_eq!(a, capture("b"));
    assert_eq!(&a[..4], b"RIFF");
    assert_eq!(a.len(), 44 + 6 * 48_000 * 4);
    let peak = a[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|s| i16::from_le_bytes(*s).unsigned_abs())
        .max()
        .unwrap();
    assert!(peak > 1_000, "silent capture (peak {peak})");
}
