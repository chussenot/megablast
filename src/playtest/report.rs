//! Simbot output: per-run rows plus mean/median/min/max aggregates, as a
//! human-readable table or JSON. Formatting is fully deterministic (fixed
//! decimals, ordered keys, no hash maps), so the same batch always renders
//! byte-identically -- diff two reports to see a balance change.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::metrics::{
    item_name, kind_name, BatchConfig, LevelStats, Outcome, RunReport, KINDS,
    PRESSURE_BUCKET_SECONDS,
};
use crate::TICKS_PER_SECOND;

/// Summary statistics of one metric over a set of runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stat {
    pub n: usize,
    pub mean: f64,
    pub median: f64,
    pub min: f64,
    pub max: f64,
}

impl Stat {
    pub fn of(values: &[f64]) -> Option<Stat> {
        if values.is_empty() {
            return None;
        }
        let mut v = values.to_vec();
        v.sort_by(f64::total_cmp);
        let n = v.len();
        let median = if n % 2 == 1 {
            v[n / 2]
        } else {
            (v[n / 2 - 1] + v[n / 2]) / 2.0
        };
        Some(Stat {
            n,
            mean: v.iter().sum::<f64>() / n as f64,
            median,
            min: v[0],
            max: v[n - 1],
        })
    }
}

/// Batch-wide metrics, in report order: `(name, value per run)`.
fn run_metrics(runs: &[RunReport]) -> Vec<(&'static str, Vec<f64>)> {
    let col = |f: &dyn Fn(&RunReport) -> f64| runs.iter().map(f).collect::<Vec<_>>();
    vec![
        ("level_reached", col(&|r| r.level_reached as f64)),
        ("score", col(&|r| r.score as f64)),
        ("playing_seconds", col(&|r| r.playing_seconds())),
        (
            "total_seconds",
            col(&|r| r.total_ticks as f64 / TICKS_PER_SECOND as f64),
        ),
        ("hits_taken", col(&|r| r.hits_taken() as f64)),
        ("lives_lost", col(&|r| r.lives_lost() as f64)),
        ("credits_collected", col(&|r| r.credits_collected as f64)),
        ("credits_spent", col(&|r| r.credits_spent as f64)),
        ("purchases", col(&|r| r.purchases.len() as f64)),
    ]
}

/// Per-level metrics over the runs that reached `level`.
fn level_metrics(levels: &[&LevelStats]) -> Vec<(&'static str, Vec<f64>)> {
    let col = |f: &dyn Fn(&LevelStats) -> f64| levels.iter().map(|l| f(l)).collect::<Vec<_>>();
    vec![
        ("playing_seconds", col(&|l| l.playing_seconds())),
        ("hits_taken", col(&|l| l.hits_taken() as f64)),
        ("lives_lost", col(&|l| l.lives_lost() as f64)),
        ("score_gained", col(&|l| l.score_gained as f64)),
        (
            "boss_ttk_seconds",
            levels.iter().filter_map(|l| l.boss_ttk_seconds()).collect(),
        ),
        ("mean_enemy_bullets", col(&|l| l.mean_bullets())),
        ("peak_enemy_bullets", col(&|l| l.bullets_peak as f64)),
        ("credits_collected", col(&|l| l.credits_collected as f64)),
        ("credits_missed", col(&|l| l.credits_missed as f64)),
        ("megablasts", col(&|l| l.megablasts as f64)),
        ("grazes", col(&|l| l.grazes as f64)),
        ("best_chain", col(&|l| l.best_chain as f64)),
        (
            "midboss_killed",
            levels
                .iter()
                .filter_map(|l| l.midboss_killed.map(|k| k as u8 as f64))
                .collect(),
        ),
        ("boss_timeout", col(&|l| l.boss_timeout as u8 as f64)),
    ]
}

fn levels_present(runs: &[RunReport]) -> Vec<usize> {
    let mut v: Vec<usize> = runs
        .iter()
        .flat_map(|r| r.levels.iter().map(|l| l.level))
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

fn level_slices(runs: &[RunReport], level: usize) -> Vec<&LevelStats> {
    runs.iter().filter_map(|r| r.level(level)).collect()
}

/// Mean per run of each cause label over `levels`.
fn cause_means(
    levels: &[&LevelStats],
    pick: fn(&LevelStats) -> &BTreeMap<String, u32>,
) -> BTreeMap<String, f64> {
    let mut sums: BTreeMap<String, f64> = BTreeMap::new();
    for l in levels {
        for (k, v) in pick(l) {
            *sums.entry(k.clone()).or_insert(0.0) += *v as f64;
        }
    }
    let n = levels.len().max(1) as f64;
    sums.into_iter().map(|(k, v)| (k, v / n)).collect()
}

/// `(bucket start seconds, mean bullets, runs contributing)` per bucket.
fn pressure_means(levels: &[&LevelStats]) -> Vec<(u64, f64, usize)> {
    let len = levels.iter().map(|l| l.pressure.len()).max().unwrap_or(0);
    (0..len)
        .map(|b| {
            let vals: Vec<f64> = levels
                .iter()
                .filter_map(|l| l.pressure_timeline().get(b).copied())
                .collect();
            let mean = vals.iter().sum::<f64>() / vals.len().max(1) as f64;
            (b as u64 * PRESSURE_BUCKET_SECONDS, mean, vals.len())
        })
        .collect()
}

/// `(spawned mean, killed mean, escaped mean, kill rate)` per kind.
fn enemy_means(levels: &[&LevelStats]) -> Vec<(usize, f64, f64, f64, Option<f64>)> {
    let n = levels.len().max(1) as f64;
    (0..KINDS.len())
        .map(|i| {
            let spawned: u32 = levels.iter().map(|l| l.spawned[i]).sum();
            let killed: u32 = levels.iter().map(|l| l.killed[i]).sum();
            let escaped: u32 = levels.iter().map(|l| l.escaped[i]).sum();
            let rate = (spawned > 0).then(|| killed as f64 / spawned as f64);
            (
                i,
                spawned as f64 / n,
                killed as f64 / n,
                escaped as f64 / n,
                rate,
            )
        })
        .collect()
}

fn outcome_counts(runs: &[RunReport]) -> [(Outcome, usize); 3] {
    [Outcome::Victory, Outcome::GameOver, Outcome::Timeout]
        .map(|o| (o, runs.iter().filter(|r| r.outcome == o).count()))
}

/// `item -> (total bought, runs that bought it)`, in first-seen order of
/// the canonical item list.
fn purchase_counts(runs: &[RunReport]) -> Vec<(&'static str, usize, usize)> {
    use crate::playtest::autopilot::SHOP_ITEMS;
    SHOP_ITEMS
        .iter()
        .map(|&item| {
            let total = runs
                .iter()
                .map(|r| r.purchases.iter().filter(|(_, i)| *i == item).count())
                .sum();
            let in_runs = runs
                .iter()
                .filter(|r| r.purchases.iter().any(|(_, i)| *i == item))
                .count();
            (item_name(item), total, in_runs)
        })
        .collect()
}

fn seed_range(cfg: &BatchConfig) -> String {
    if cfg.runs <= 1 {
        cfg.seed.to_string()
    } else {
        format!(
            "{}..{}",
            cfg.seed,
            cfg.seed.wrapping_add(cfg.runs as u64 - 1)
        )
    }
}

fn pct(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.0
    } else {
        100.0 * part as f64 / whole as f64
    }
}

// ---------------------------------------------------------------- table

fn stat_header(out: &mut String, indent: &str) {
    let _ = writeln!(
        out,
        "{indent}{:<24} {:>4} {:>10} {:>10} {:>10} {:>10}",
        "metric", "n", "mean", "median", "min", "max"
    );
}

fn stat_row(out: &mut String, indent: &str, name: &str, values: &[f64]) {
    match Stat::of(values) {
        Some(s) => {
            let _ = writeln!(
                out,
                "{indent}{name:<24} {:>4} {:>10.2} {:>10.2} {:>10.2} {:>10.2}",
                s.n, s.mean, s.median, s.min, s.max
            );
        }
        None => {
            let _ = writeln!(
                out,
                "{indent}{name:<24} {:>4} {:>10} {:>10} {:>10} {:>10}",
                0, "-", "-", "-", "-"
            );
        }
    }
}

fn map_line(map: &BTreeMap<String, f64>) -> String {
    if map.is_empty() {
        return "none".to_string();
    }
    map.iter()
        .map(|(k, v)| format!("{k} {v:.2}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The default human-readable report.
pub fn render_table(cfg: &BatchConfig, runs: &[RunReport]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "simbot -- skill={} seeds={} runs={} max_minutes={:.1}",
        cfg.skill,
        seed_range(cfg),
        runs.len(),
        cfg.max_minutes
    );
    let levels = levels_present(runs);

    let _ = writeln!(out, "\nPER RUN");
    let mut header = format!(
        "{:>6}  {:<9} {:>3} {:>7} {:>7}",
        "seed", "outcome", "lvl", "score", "play_s"
    );
    for l in &levels {
        let _ = write!(header, " {:>7}", format!("L{l}_s"));
    }
    let _ = write!(
        header,
        " {:>5} {:>5} {:>6} {:>6}  purchases",
        "hits", "lives", "cr_in", "spent"
    );
    let _ = writeln!(out, "{header}");
    for r in runs {
        let mut row = format!(
            "{:>6}  {:<9} {:>3} {:>7} {:>7.1}",
            r.seed,
            r.outcome.name(),
            r.level_reached,
            r.score,
            r.playing_seconds()
        );
        for l in &levels {
            match r.level(*l) {
                Some(ls) => {
                    let _ = write!(row, " {:>7.1}", ls.playing_seconds());
                }
                None => {
                    let _ = write!(row, " {:>7}", "-");
                }
            }
        }
        let bought = if r.purchases.is_empty() {
            "-".to_string()
        } else {
            r.purchases
                .iter()
                .map(|(_, i)| item_name(*i))
                .collect::<Vec<_>>()
                .join(",")
        };
        let _ = writeln!(
            row,
            " {:>5} {:>5} {:>6} {:>6}  {bought}",
            r.hits_taken(),
            r.lives_lost(),
            r.credits_collected,
            r.credits_spent
        );
        out.push_str(&row);
    }

    let _ = writeln!(out, "\nAGGREGATE over {} runs", runs.len());
    let outcomes = outcome_counts(runs)
        .iter()
        .map(|(o, c)| format!("{} {} ({:.1}%)", o.name(), c, pct(*c, runs.len())))
        .collect::<Vec<_>>()
        .join("  ");
    let _ = writeln!(out, "outcomes: {outcomes}");
    stat_header(&mut out, "");
    for (name, values) in run_metrics(runs) {
        stat_row(&mut out, "", name, &values);
    }
    let bought = purchase_counts(runs)
        .iter()
        .filter(|(_, total, _)| *total > 0)
        .map(|(name, total, in_runs)| format!("{name} {total} (in {in_runs} runs)"))
        .collect::<Vec<_>>()
        .join(", ");
    let _ = writeln!(
        out,
        "purchases: {}",
        if bought.is_empty() { "none" } else { &bought }
    );

    for level in levels {
        let ls = level_slices(runs, level);
        let cleared = ls.iter().filter(|l| l.cleared).count();
        let _ = writeln!(
            out,
            "\nLEVEL {level} -- reached by {} runs, cleared by {cleared} ({:.1}%)",
            ls.len(),
            pct(cleared, ls.len())
        );
        stat_header(&mut out, "  ");
        for (name, values) in level_metrics(&ls) {
            stat_row(&mut out, "  ", name, &values);
        }
        let _ = writeln!(
            out,
            "  hits by cause (mean/run): {}",
            map_line(&cause_means(&ls, |l| &l.hits))
        );
        let _ = writeln!(
            out,
            "  lives lost by cause (mean/run): {}",
            map_line(&cause_means(&ls, |l| &l.deaths))
        );
        let _ = writeln!(
            out,
            "  {:<10} {:>9} {:>9} {:>7} {:>9}   (means per run)",
            "enemy", "spawned", "killed", "kill%", "escaped"
        );
        for (i, spawned, killed, escaped, rate) in enemy_means(&ls) {
            if spawned == 0.0 && killed == 0.0 {
                continue;
            }
            let rate = rate.map_or("-".to_string(), |r| format!("{:.1}", r * 100.0));
            let _ = writeln!(
                out,
                "  {:<10} {:>9.2} {:>9.2} {:>7} {:>9.2}",
                kind_name(KINDS[i]),
                spawned,
                killed,
                rate,
                escaped
            );
        }
        let _ = writeln!(
            out,
            "  pressure: mean enemy bullets on screen per {PRESSURE_BUCKET_SECONDS} s of playing time (runs)"
        );
        let buckets = pressure_means(&ls);
        for chunk in buckets.chunks(6) {
            let line = chunk
                .iter()
                .map(|(start, mean, n)| format!("{start:>3}s {mean:>5.2} ({n:>2})"))
                .collect::<Vec<_>>()
                .join(" | ");
            let _ = writeln!(out, "    {line}");
        }
    }
    out
}

// ----------------------------------------------------------------- json

/// Minimal ordered JSON value; enough for simbot without a serde dep.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    /// Written with exactly 3 decimals (deterministic, diff-friendly).
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn obj<K: Into<String>>(pairs: Vec<(K, Json)>) -> Json {
        Json::Obj(pairs.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }

    fn opt_num(v: Option<f64>) -> Json {
        v.map_or(Json::Null, Json::Num)
    }

    fn stat(values: &[f64]) -> Json {
        match Stat::of(values) {
            Some(s) => Json::obj(vec![
                ("n", Json::Int(s.n as i64)),
                ("mean", Json::Num(s.mean)),
                ("median", Json::Num(s.median)),
                ("min", Json::Num(s.min)),
                ("max", Json::Num(s.max)),
            ]),
            None => Json::obj(vec![("n", Json::Int(0))]),
        }
    }

    pub fn write(&self, out: &mut String, indent: usize) {
        let pad = |n: usize| "  ".repeat(n);
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(i) => {
                let _ = write!(out, "{i}");
            }
            Json::Num(f) if f.is_finite() => {
                let _ = write!(out, "{f:.3}");
            }
            Json::Num(_) => out.push_str("null"),
            Json::Str(s) => {
                out.push('"');
                for c in s.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        c if (c as u32) < 0x20 => {
                            let _ = write!(out, "\\u{:04x}", c as u32);
                        }
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            Json::Arr(items) if items.is_empty() => out.push_str("[]"),
            Json::Arr(items) => {
                // Arrays of scalars stay on one line (timelines, lists).
                if items
                    .iter()
                    .all(|i| !matches!(i, Json::Arr(_) | Json::Obj(_)))
                {
                    out.push('[');
                    for (i, item) in items.iter().enumerate() {
                        if i > 0 {
                            out.push_str(", ");
                        }
                        item.write(out, indent);
                    }
                    out.push(']');
                    return;
                }
                out.push_str("[\n");
                for (i, item) in items.iter().enumerate() {
                    out.push_str(&pad(indent + 1));
                    item.write(out, indent + 1);
                    out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(indent));
                out.push(']');
            }
            Json::Obj(pairs) if pairs.is_empty() => out.push_str("{}"),
            Json::Obj(pairs) => {
                out.push_str("{\n");
                for (i, (k, v)) in pairs.iter().enumerate() {
                    out.push_str(&pad(indent + 1));
                    Json::Str(k.clone()).write(out, indent + 1);
                    out.push_str(": ");
                    v.write(out, indent + 1);
                    out.push_str(if i + 1 < pairs.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(indent));
                out.push('}');
            }
        }
    }
}

fn count_map(map: &BTreeMap<String, u32>) -> Json {
    Json::Obj(
        map.iter()
            .map(|(k, v)| (k.clone(), Json::Int(*v as i64)))
            .collect(),
    )
}

fn mean_map(map: &BTreeMap<String, f64>) -> Json {
    Json::Obj(
        map.iter()
            .map(|(k, v)| (k.clone(), Json::Num(*v)))
            .collect(),
    )
}

fn level_json(l: &LevelStats) -> Json {
    let enemies = KINDS
        .iter()
        .enumerate()
        .map(|(i, k)| {
            (
                kind_name(*k).to_string(),
                Json::obj(vec![
                    ("spawned", Json::Int(l.spawned[i] as i64)),
                    ("killed", Json::Int(l.killed[i] as i64)),
                    ("escaped", Json::Int(l.escaped[i] as i64)),
                ]),
            )
        })
        .collect();
    Json::obj(vec![
        ("level", Json::Int(l.level as i64)),
        ("cleared", Json::Bool(l.cleared)),
        ("playing_seconds", Json::Num(l.playing_seconds())),
        ("score_gained", Json::Int(l.score_gained as i64)),
        ("hits_taken", Json::Int(l.hits_taken() as i64)),
        ("lives_lost", Json::Int(l.lives_lost() as i64)),
        ("hits_by_cause", count_map(&l.hits)),
        ("lives_lost_by_cause", count_map(&l.deaths)),
        ("enemies", Json::Obj(enemies)),
        ("boss_ttk_seconds", Json::opt_num(l.boss_ttk_seconds())),
        ("mean_enemy_bullets", Json::Num(l.mean_bullets())),
        ("peak_enemy_bullets", Json::Int(l.bullets_peak as i64)),
        ("credits_collected", Json::Int(l.credits_collected as i64)),
        ("credits_missed", Json::Int(l.credits_missed as i64)),
        ("megablasts", Json::Int(l.megablasts as i64)),
        ("grazes", Json::Int(l.grazes as i64)),
        ("best_chain", Json::Int(l.best_chain as i64)),
        ("boss_timeout", Json::Bool(l.boss_timeout)),
        (
            "pressure_timeline",
            Json::Arr(l.pressure_timeline().into_iter().map(Json::Num).collect()),
        ),
    ])
}

fn run_json(r: &RunReport) -> Json {
    Json::obj(vec![
        ("seed", Json::Int(r.seed as i64)),
        ("outcome", Json::Str(r.outcome.name().to_string())),
        ("level_reached", Json::Int(r.level_reached as i64)),
        ("score", Json::Int(r.score as i64)),
        (
            "total_seconds",
            Json::Num(r.total_ticks as f64 / TICKS_PER_SECOND as f64),
        ),
        ("playing_seconds", Json::Num(r.playing_seconds())),
        ("hits_taken", Json::Int(r.hits_taken() as i64)),
        ("lives_lost", Json::Int(r.lives_lost() as i64)),
        ("credits_collected", Json::Int(r.credits_collected as i64)),
        ("credits_spent", Json::Int(r.credits_spent as i64)),
        ("credits_refunded", Json::Int(r.credits_refunded as i64)),
        (
            "purchases",
            Json::Arr(
                r.purchases
                    .iter()
                    .map(|(lvl, item)| {
                        Json::obj(vec![
                            ("after_level", Json::Int(*lvl as i64)),
                            ("item", Json::Str(item_name(*item).to_string())),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "levels",
            Json::Arr(r.levels.iter().map(level_json).collect()),
        ),
    ])
}

/// The `--json` report: config, every run, and the aggregate.
pub fn render_json(cfg: &BatchConfig, runs: &[RunReport]) -> String {
    let outcomes = outcome_counts(runs)
        .iter()
        .map(|(o, c)| (o.name().to_string(), Json::Int(*c as i64)))
        .collect();
    let metrics = run_metrics(runs)
        .into_iter()
        .map(|(name, v)| (name.to_string(), Json::stat(&v)))
        .collect();
    let purchases = purchase_counts(runs)
        .into_iter()
        .map(|(name, total, in_runs)| {
            (
                name.to_string(),
                Json::obj(vec![
                    ("total", Json::Int(total as i64)),
                    ("runs", Json::Int(in_runs as i64)),
                ]),
            )
        })
        .collect();
    let levels = levels_present(runs)
        .into_iter()
        .map(|level| {
            let ls = level_slices(runs, level);
            let enemies = enemy_means(&ls)
                .into_iter()
                .map(|(i, spawned, killed, escaped, rate)| {
                    (
                        kind_name(KINDS[i]).to_string(),
                        Json::obj(vec![
                            ("spawned_mean", Json::Num(spawned)),
                            ("killed_mean", Json::Num(killed)),
                            ("escaped_mean", Json::Num(escaped)),
                            ("kill_rate", Json::opt_num(rate)),
                        ]),
                    )
                })
                .collect();
            let pressure = pressure_means(&ls)
                .into_iter()
                .map(|(start, mean, n)| {
                    Json::obj(vec![
                        ("start_seconds", Json::Int(start as i64)),
                        ("mean", Json::Num(mean)),
                        ("n", Json::Int(n as i64)),
                    ])
                })
                .collect();
            Json::obj(vec![
                ("level", Json::Int(level as i64)),
                ("runs_reached", Json::Int(ls.len() as i64)),
                (
                    "runs_cleared",
                    Json::Int(ls.iter().filter(|l| l.cleared).count() as i64),
                ),
                (
                    "metrics",
                    Json::Obj(
                        level_metrics(&ls)
                            .into_iter()
                            .map(|(name, v)| (name.to_string(), Json::stat(&v)))
                            .collect(),
                    ),
                ),
                (
                    "hits_by_cause_mean",
                    mean_map(&cause_means(&ls, |l| &l.hits)),
                ),
                (
                    "lives_lost_by_cause_mean",
                    mean_map(&cause_means(&ls, |l| &l.deaths)),
                ),
                ("enemies", Json::Obj(enemies)),
                ("pressure_timeline", Json::Arr(pressure)),
            ])
        })
        .collect();

    let doc = Json::obj(vec![
        ("tool", Json::Str("simbot".to_string())),
        ("format_version", Json::Int(1)),
        (
            "config",
            Json::obj(vec![
                ("seed", Json::Int(cfg.seed as i64)),
                ("runs", Json::Int(cfg.runs as i64)),
                ("skill", Json::Str(cfg.skill.name().to_string())),
                ("max_minutes", Json::Num(cfg.max_minutes)),
                (
                    "pressure_bucket_seconds",
                    Json::Int(PRESSURE_BUCKET_SECONDS as i64),
                ),
            ]),
        ),
        ("runs", Json::Arr(runs.iter().map(run_json).collect())),
        (
            "aggregate",
            Json::obj(vec![
                ("outcomes", Json::Obj(outcomes)),
                ("metrics", Json::Obj(metrics)),
                ("purchases", Json::Obj(purchases)),
                ("levels", Json::Arr(levels)),
            ]),
        ),
    ]);
    let mut out = String::new();
    doc.write(&mut out, 0);
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playtest::metrics::run_batch;
    use crate::playtest::Skill;

    #[test]
    fn stat_median_handles_odd_and_even_counts() {
        let s = Stat::of(&[3.0, 1.0, 2.0]).unwrap();
        assert_eq!((s.median, s.min, s.max, s.mean), (2.0, 1.0, 3.0, 2.0));
        let s = Stat::of(&[4.0, 1.0, 2.0, 3.0]).unwrap();
        assert_eq!(s.median, 2.5);
        assert!(Stat::of(&[]).is_none());
    }

    #[test]
    fn json_escapes_and_formats_deterministically() {
        let mut out = String::new();
        Json::obj(vec![
            ("a", Json::Str("q\"\\\n".to_string())),
            ("b", Json::Num(1.0 / 3.0)),
            ("c", Json::Arr(vec![Json::Int(1), Json::Null])),
        ])
        .write(&mut out, 0);
        assert_eq!(
            out,
            "{\n  \"a\": \"q\\\"\\\\\\n\",\n  \"b\": 0.333,\n  \"c\": [1, null]\n}"
        );
    }

    #[test]
    fn same_batch_renders_byte_identically() {
        let cfg = BatchConfig {
            seed: 3,
            runs: 2,
            skill: Skill::Average,
            max_minutes: 1.0,
            jobs: 2,
        };
        let a = run_batch(&cfg);
        let b = run_batch(&cfg);
        assert_eq!(render_table(&cfg, &a), render_table(&cfg, &b));
        assert_eq!(render_json(&cfg, &a), render_json(&cfg, &b));
        assert!(render_table(&cfg, &a).contains("LEVEL 1"));
    }
}
