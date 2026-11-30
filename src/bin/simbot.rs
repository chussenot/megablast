//! `simbot`: plays complete Megablast games headless with the Autopilot
//! bot, as fast as the CPU allows (no rendering), and prints balance
//! metrics per run plus mean/median/min/max aggregates.
//!
//! ```text
//! simbot [--seed N] [--runs K] [--skill novice|average|expert]
//!        [--max-minutes M] [--jobs J] [--json]
//! ```
//!
//! Runs seeds `N..N+K`. Same arguments => byte-identical stdout (the
//! thread count `--jobs` never changes results). Wall-clock timing goes to
//! stderr only. See docs/TOOLING.md for what every metric means.

use std::process::ExitCode;
use std::time::Instant;

use megablast::playtest::metrics::{run_batch, BatchConfig};
use megablast::playtest::{report, Skill};

const USAGE: &str = "\
usage: simbot [--seed N] [--runs K] [--skill novice|average|expert]
              [--max-minutes M] [--jobs J] [--json]

  --seed N         first seed (default 1); runs use seeds N..N+K-1
  --runs K         number of complete games (default 10)
  --skill S        autopilot skill: novice, average or expert (default average)
  --max-minutes M  cap on simulated minutes per run (default 20); hitting it
                   ends the run as 'timeout'
  --jobs J         worker threads (default: all CPUs); never changes results
  --json           machine-readable JSON instead of the table";

struct Args {
    cfg: BatchConfig,
    json: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut cfg = BatchConfig {
        seed: 1,
        runs: 10,
        skill: Skill::Average,
        max_minutes: 20.0,
        jobs: std::thread::available_parallelism().map_or(1, |n| n.get()),
    };
    let mut json = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match arg.as_str() {
            "--seed" => cfg.seed = parse_num(&value("--seed")?, "--seed")?,
            "--runs" => cfg.runs = parse_num(&value("--runs")?, "--runs")?,
            "--skill" => cfg.skill = value("--skill")?.parse()?,
            "--max-minutes" => {
                cfg.max_minutes = parse_num(&value("--max-minutes")?, "--max-minutes")?;
                if !cfg.max_minutes.is_finite() || cfg.max_minutes <= 0.0 {
                    return Err("--max-minutes must be > 0".to_string());
                }
            }
            "--jobs" => cfg.jobs = parse_num::<usize>(&value("--jobs")?, "--jobs")?.max(1),
            "--json" => json = true,
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    if cfg.runs == 0 {
        return Err("--runs must be at least 1".to_string());
    }
    Ok(Args { cfg, json })
}

fn parse_num<T: std::str::FromStr>(s: &str, name: &str) -> Result<T, String> {
    s.parse()
        .map_err(|_| format!("{name}: '{s}' is not a valid number"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Args { cfg, json } = match parse(&args) {
        Ok(a) => a,
        Err(e) if e.is_empty() => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("simbot: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    let started = Instant::now();
    let runs = run_batch(&cfg);
    let out = if json {
        report::render_json(&cfg, &runs)
    } else {
        report::render_table(&cfg, &runs)
    };
    print!("{out}");
    let sim_seconds: f64 = runs
        .iter()
        .map(|r| r.total_ticks as f64 / megablast::TICKS_PER_SECOND as f64)
        .sum();
    eprintln!(
        "simbot: {} runs, {:.0} simulated s in {:.2} s wall ({} jobs)",
        runs.len(),
        sim_seconds,
        started.elapsed().as_secs_f64(),
        cfg.jobs
    );
    ExitCode::SUCCESS
}
