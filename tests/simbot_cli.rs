//! End-to-end checks of the `simbot` binary: same arguments must give
//! byte-identical stdout (the contract balance diffs rely on), whatever
//! the thread count.

use std::process::Command;

fn simbot(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_simbot"))
        .args(args)
        .output()
        .expect("failed to run simbot")
}

fn stdout_of(args: &[&str]) -> Vec<u8> {
    let out = simbot(args);
    assert!(
        out.status.success(),
        "simbot {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

const SHORT_BATCH: [&str; 8] = [
    "--seed",
    "5",
    "--runs",
    "3",
    "--skill",
    "average",
    "--max-minutes",
    "1",
];

#[test]
fn same_args_give_byte_identical_table_output() {
    let a = stdout_of(&SHORT_BATCH);
    let b = stdout_of(&SHORT_BATCH);
    assert_eq!(a, b);
    let text = String::from_utf8(a).expect("utf-8 output");
    assert!(text.starts_with("simbot -- skill=average seeds=5..7 runs=3"));
    assert!(text.contains("AGGREGATE over 3 runs"));
}

#[test]
fn same_args_give_byte_identical_json_regardless_of_jobs() {
    let mut one = SHORT_BATCH.to_vec();
    one.extend(["--json", "--jobs", "1"]);
    let mut three = SHORT_BATCH.to_vec();
    three.extend(["--json", "--jobs", "3"]);
    let a = stdout_of(&one);
    let b = stdout_of(&one);
    let c = stdout_of(&three);
    assert_eq!(a, b);
    assert_eq!(a, c, "--jobs must not change the report");
    let text = String::from_utf8(a).expect("utf-8 output");
    assert!(text.starts_with("{\n  \"tool\": \"simbot\""));
    assert!(text.trim_end().ends_with('}'));
}

#[test]
fn bad_arguments_exit_with_usage_error() {
    let out = simbot(&["--skill", "godlike"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage: simbot"));
}
