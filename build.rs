//! Renders the soundtrack (docs/AUDIO.md, MUSIC_PRODUCTION.md §5) into
//! `$OUT_DIR/audio/`: every `audio/music/<cue>/<cue>.score` to QOA, every
//! `audio/sfx/<event>.score` to mono mu-law at 22,050 Hz. Nothing rendered
//! is committed. Without the `audio` feature this does nothing.
//!
//! It also writes `$OUT_DIR/rigs.rs`: every file the live themes' rigs
//! read (each score, its includes, its sample maps and their samples,
//! `Score::inputs` and `Score::samples`), as `include_bytes!` keyed by
//! the path the engine asks for, so the game opens the rigs from its own
//! bytes wherever the binary runs (docs/AUDIO.md, "Live music").

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "audio")]
    audio::render_all();
}

#[cfg(feature = "audio")]
mod audio {
    use std::fs;
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use sonomorph::advanced::{fold_effect, render_score, Score, LIBRARY};
    use sonomorph::chip8::mulaw;

    struct Job {
        score: PathBuf,
        out: PathBuf,
        /// Every file the render reads besides the library's samples: the
        /// score, its includes at any depth and its sample maps, as the
        /// score itself names them (`Score::inputs`).
        inputs: Vec<PathBuf>,
        music: bool,
    }

    /// What `score` reads, resolved. A score that does not parse fails
    /// the build here, with the studio's own message.
    fn inputs(score: &Path) -> Vec<PathBuf> {
        Score::open(score)
            .unwrap_or_else(|e| panic!("{}: {e}", score.display()))
            .inputs()
            .iter()
            .map(|i| i.path.clone())
            .collect()
    }

    fn files(dir: &Path, ext: &[&str]) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| ext.iter().any(|e| x == *e)))
            .collect();
        v.sort();
        v
    }

    /// The cues that play live (`audio::live::LIVE`), by score name.
    const LIVE: [&str; 4] = ["sector1", "sector2", "sector3", "boss"];

    /// Writes `$OUT_DIR/rigs.rs`: `SCORES`, each live cue's score path as
    /// the engine will be asked for it, and `FILES`, every file those
    /// rigs read, sorted by path for a binary search, each embedded once
    /// however many rigs share it.
    fn embed_rigs(root: &Path, out_dir: &Path) {
        let mut scores = Vec::new();
        let mut files: Vec<PathBuf> = Vec::new();
        for cue in LIVE {
            let path = root.join("music").join(cue).join(format!("{cue}.score"));
            let score = Score::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let inputs = score.inputs();
            // The engine asks for the score by the string it was opened with.
            scores.push((cue, inputs[0].path.clone()));
            files.extend(inputs.iter().map(|i| i.path.clone()));
            files.extend(
                score
                    .samples()
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display())),
            );
        }
        files.sort();
        files.dedup();
        for p in &files {
            println!("cargo:rerun-if-changed={}", p.display());
        }
        let quote = |p: &Path| format!("{:?}", p.to_str().expect("a UTF-8 path"));
        let mut src = String::from(
            "// Written by build.rs: what the live rigs read, embedded.
             /// Each live cue's score, by cue name, as the engine is asked for it.
             pub static SCORES: &[(&str, &str)] = &[
",
        );
        for (cue, path) in &scores {
            src.push_str(&format!(
                "    ({cue:?}, {}),
",
                quote(path)
            ));
        }
        src.push_str(
            "];
             /// Every file the rigs read, by the path the engine asks for, sorted.
             pub static FILES: &[(&str, &[u8])] = &[
",
        );
        for p in &files {
            let q = quote(p);
            src.push_str(&format!(
                "    ({q}, include_bytes!({q})),
"
            ));
        }
        src.push_str(
            "];
",
        );
        let dest = out_dir.join("rigs.rs");
        if fs::read_to_string(&dest).ok().as_deref() != Some(&src) {
            fs::write(&dest, src).unwrap_or_else(|e| panic!("{}: {e}", dest.display()));
        }
    }

    pub fn render_all() {
        let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("audio");
        let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let out = out_dir.join("audio");
        fs::create_dir_all(&out).unwrap();
        embed_rigs(&root, &out_dir);
        println!("cargo:rerun-if-changed={}", root.join("music").display());
        println!("cargo:rerun-if-changed={}", root.join("sfx").display());

        let mut jobs = Vec::new();
        for cue in [
            "title", "sector1", "sector2", "sector3", "boss", "warning", "clear", "shop",
            "gameover", "victory", "logo",
        ] {
            let score = root.join("music").join(cue).join(format!("{cue}.score"));
            jobs.push(Job {
                inputs: inputs(&score),
                score,
                out: out.join(format!("{cue}.qoa")),
                music: true,
            });
        }
        for score in files(&root.join("sfx"), &["score"]) {
            let name = score.file_stem().unwrap().to_str().unwrap().to_owned();
            jobs.push(Job {
                inputs: inputs(&score),
                score,
                out: out.join(format!("{name}.ulaw")),
                music: false,
            });
        }
        for p in jobs.iter().flat_map(|j| &j.inputs) {
            println!("cargo:rerun-if-changed={}", p.display());
        }

        // Longest first (the music), one score per thread: the studio is
        // reentrant. A render is skipped when its inputs hash unchanged,
        // and only the files a score reads count: editing one cue's
        // include renders that cue, not every cue that shares its folder.
        let next = AtomicUsize::new(0);
        let errors = Mutex::new(Vec::new());
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        std::thread::scope(|s| {
            for _ in 0..threads.min(jobs.len()) {
                s.spawn(|| {
                    while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if let Err(e) = render(job) {
                            errors.lock().unwrap().push(e);
                        }
                    }
                });
            }
        });
        let errors = errors.into_inner().unwrap();
        assert!(
            errors.is_empty(),
            "audio render failed:\n{}",
            errors.join("\n")
        );
    }

    fn render(job: &Job) -> Result<(), String> {
        let mut h = DefaultHasher::new();
        LIBRARY.hash(&mut h); // the path names the pinned Sonomorph checkout
        for p in &job.inputs {
            p.hash(&mut h);
            fs::read(p)
                .map_err(|e| format!("{}: {e}", p.display()))?
                .hash(&mut h);
        }
        let stamp = format!("{:016x}", h.finish());
        let stamp_path = job.out.with_extension("hash");
        if job.out.exists() && fs::read_to_string(&stamp_path).ok().as_deref() == Some(&stamp) {
            return Ok(());
        }
        let fail = |e: sonomorph::advanced::RenderError| format!("{}: {e}", job.score.display());
        let bytes = if job.music {
            render_score(&job.score, None).map_err(fail)?.to_qoa()
        } else {
            let s16 = render_score(&job.score, Some(44_100))
                .map_err(fail)?
                .to_s16();
            fold_effect(&s16).into_iter().map(mulaw::encode).collect()
        };
        fs::write(&job.out, bytes).map_err(|e| e.to_string())?;
        fs::write(stamp_path, stamp).map_err(|e| e.to_string())
    }
}
