//! Live music (docs/AUDIO.md, "Live music"): the sector themes and the
//! boss theme played by Sonomorph's studio while the game runs, so their
//! mix follows the game ([`Mood`]) where the pre-rendered loops could only
//! be swapped.
//!
//! [`Band`] is the whole output: the effects mixer (effects, stingers and
//! the loops that stay pre-rendered) plus the live passes, summed under the
//! mixer's own soft limit. It has no device and no clock: the game's audio
//! callback and `audiocap` drive it the same way, so the same commands at
//! the same frames render the same samples.
//!
//! A theme is one studio, opened to loop (`Studio::open_live_looping_in`,
//! Sonomorph 0.2.0): every pass plays the score's notes again with the
//! effects running on across the seam, as the pre-rendered loop's passes
//! did, so a theme holds one studio for as long as it plays. A [`Pass`]
//! is a studio sounding: the theme, or the one fading out under it.
//!
//! Every studio is opened in one [`Library`]: the orchestra is decoded
//! once and shared by the themes, warmed ahead on the loader thread, so
//! a theme change costs a parse. The library reads from the bytes
//! `build.rs` embedded ([`rigs`]), never from a file, so the game plays
//! live wherever the binary runs.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

use sonomorph::advanced::qoa::QoaStream;
use sonomorph::advanced::{
    Clip, Command, Library, Mixer, MixerConfig, Param, Sound, Studio, Target, TargetKind,
    BLOCK_FRAMES,
};
use sonomorph::output::Mix;

use super::{mixer_config, Cue};

/// The loops that play live. Each one's score is its own rig.
pub const LIVE: [Cue; 4] = [Cue::Sector1, Cue::Sector2, Cue::Sector3, Cue::Boss];

/// What the live rigs read, embedded by `build.rs`: each cue's score path
/// as the engine asks for it, and every file under that path.
pub mod rigs {
    include!(concat!(env!("OUT_DIR"), "/rigs.rs"));

    /// The bytes of the file the engine asks for, if the build embedded
    /// it.
    pub fn file(path: &std::path::Path) -> Option<&'static [u8]> {
        let path = path.to_str()?;
        FILES
            .binary_search_by(|(p, _)| p.cmp(&path))
            .ok()
            .map(|i| FILES[i].1)
    }

    /// A live cue's score, as the engine is asked for it.
    pub fn score(cue: super::Cue) -> Option<&'static str> {
        SCORES
            .iter()
            .find(|(name, _)| *name == cue.name())
            .map(|(_, path)| *path)
    }
}

/// The game's one library: the orchestra decoded once for every theme,
/// read from the embedded files.
pub fn library() -> Arc<Library> {
    Library::open_from(|path: &Path| rigs::file(path))
}

/// Passes sounding at most: a theme, the theme fading out under it, and
/// room for a quick change. Allocated once.
const MAX_PASSES: usize = 4;

/// What the game asks of the live music, once a tick (`Director::mood`).
/// Every field is an offset from the score as written; the default is the
/// score as composed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Mood {
    /// Synth and electronic filters, in octaves (bullet density).
    pub cutoff: f32,
    /// The drum and percussion buses, in dB (chain multiplier).
    pub drums_db: f32,
    /// 0 to 1, the last hull point: the orchestra recedes, the bass
    /// comes forward and grinds.
    pub danger: f32,
    /// Every pitched instrument, in cents (boss phase).
    pub cents: f32,
}

/// A theme's studio and the targets the mood moves, found by name.
pub struct Rig {
    studio: Studio,
    filters: Vec<Target>,
    drums: Vec<Target>,
    orchestra: Option<Target>,
    bass: Option<Target>,
    grind: Option<Target>,
    pitched: Vec<Target>,
}

impl Rig {
    /// Opens `cue`'s score live at `rate`, looping, in `library`: the
    /// slow part (parses the score, and decodes what the library does not
    /// hold yet), never on the audio thread.
    pub fn open(cue: Cue, rate: u32, library: &Arc<Library>) -> Result<Self, String> {
        let path = rigs::score(cue).ok_or_else(|| format!("{}: not a live cue", cue.name()))?;
        let studio =
            Studio::open_live_looping_in(path, Some(rate), library).map_err(|e| e.to_string())?;
        let names = studio.names(TargetKind::Instrument);
        let pick = |keep: &dyn Fn(&str) -> bool| -> Vec<Target> {
            (0..names.len())
                .filter(|&i| keep(&names[i]))
                .filter_map(|i| u8::try_from(i).ok().map(Target::Instrument))
                .collect()
        };
        let bus = |name| studio.find(TargetKind::Bus, name);
        Ok(Self {
            filters: pick(&|n| n.starts_with("synth_") || n.starts_with("electronic_")),
            drums: [bus("drums"), bus("percussion")]
                .into_iter()
                .flatten()
                .collect(),
            orchestra: bus("orchestra"),
            bass: bus("bass"),
            grind: studio.find(TargetKind::Instrument, "synth_bass"),
            // The drum machine is left alone: a key change moves the band,
            // not the kit.
            pitched: pick(&|n| !n.starts_with("kit_") && n != "percussion"),
            studio,
        })
    }

    /// Moves what changed from `from` to `to`. A refusal (a value out of
    /// range) leaves that parameter where it was.
    fn apply(&mut self, from: &Mood, to: &Mood) {
        let st = &mut self.studio;
        let mut set = |targets: &[Target], param, value| {
            for &t in targets {
                let _ = st.set(t, param, value);
            }
        };
        if from.cutoff != to.cutoff {
            set(&self.filters, Param::Cutoff, to.cutoff);
        }
        if from.drums_db != to.drums_db {
            set(&self.drums, Param::Gain, to.drums_db);
        }
        if from.danger != to.danger {
            set(self.orchestra.as_slice(), Param::Gain, -6.0 * to.danger);
            set(self.bass.as_slice(), Param::Gain, 2.0 * to.danger);
            set(self.grind.as_slice(), Param::Drive, 0.5 * to.danger);
        }
        if from.cents != to.cents {
            set(&self.pitched, Param::Pitch, to.cents);
        }
    }
}

/// Where studios are opened and dropped: on a thread for the device (the
/// callback must not wait on a parse), or at once for `audiocap`, which
/// is what keeps a capture deterministic. Either holds the game's one
/// [`Library`].
pub enum Loader {
    Inline {
        library: Arc<Library>,
        ready: VecDeque<(Cue, Result<Rig, String>)>,
    },
    Thread {
        library: Arc<Library>,
        jobs: Sender<Job>,
        done: Receiver<(Cue, Result<Rig, String>)>,
    },
}

pub enum Job {
    Open(Cue, u32),
    Drop(Rig),
}

impl Loader {
    pub fn inline() -> Self {
        Self::Inline {
            library: library(),
            ready: VecDeque::new(),
        }
    }

    /// A thread that opens studios and drops the ones the callback is
    /// done with (freeing is no job for an audio callback), and, when it
    /// has nothing else to do, warms the library with every live theme's
    /// maps, so that by the time a theme is asked for it costs a parse.
    pub fn thread() -> Self {
        let library = library();
        let (jobs, inbox) = std::sync::mpsc::channel::<Job>();
        let (results, done) = std::sync::mpsc::channel();
        let warm_in = Arc::clone(&library);
        std::thread::spawn(move || {
            let mut to_warm: VecDeque<Cue> = LIVE.into();
            loop {
                // A job waiting comes first; a theme asked for is not
                // kept waiting on the themes that are not.
                let job = if to_warm.is_empty() {
                    inbox.recv().ok()
                } else {
                    match inbox.try_recv() {
                        Ok(job) => Some(job),
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            let cue = to_warm.pop_front().expect("not empty");
                            if let Some(path) = rigs::score(cue) {
                                if let Err(e) = warm_in.warm(path) {
                                    eprintln!("megablast: warming {}: {e}", cue.name());
                                }
                            }
                            continue;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
                    }
                };
                let Some(job) = job else { return };
                if let Job::Open(cue, rate) = job {
                    if results.send((cue, Rig::open(cue, rate, &warm_in))).is_err() {
                        return;
                    }
                }
            }
        });
        Self::Thread {
            library,
            jobs,
            done,
        }
    }

    /// The library the studios share.
    pub fn library(&self) -> &Arc<Library> {
        match self {
            Self::Inline { library, .. } | Self::Thread { library, .. } => library,
        }
    }

    fn open(&mut self, cue: Cue, rate: u32) {
        match self {
            Self::Inline { library, ready } => {
                ready.push_back((cue, Rig::open(cue, rate, library)));
            }
            Self::Thread { jobs, .. } => {
                let _ = jobs.send(Job::Open(cue, rate));
            }
        }
    }

    fn retire(&mut self, rig: Rig) {
        if let Self::Thread { jobs, .. } = self {
            let _ = jobs.send(Job::Drop(rig));
        }
    }

    fn poll(&mut self) -> Option<(Cue, Result<Rig, String>)> {
        match self {
            Self::Inline { ready, .. } => ready.pop_front(),
            Self::Thread { done, .. } => done.try_recv().ok(),
        }
    }
}

/// A live theme sounding: its studio, looping, and its fade.
struct Pass {
    rig: Rig,
    /// The mood the studio has been given.
    mood: Mood,
    /// Frames rendered.
    age: usize,
    level: f32,
    target: f32,
    carry: [f32; 2 * BLOCK_FRAMES],
    at: usize,
    len: usize,
}

impl Pass {
    fn new(rig: Rig) -> Self {
        Self {
            rig,
            mood: Mood::default(),
            age: 0,
            level: 0.0,
            target: 1.0,
            carry: [0.0; 2 * BLOCK_FRAMES],
            at: 0,
            len: 0,
        }
    }

    fn next(&mut self) -> (f32, f32) {
        if self.at == self.len {
            self.at = 0;
            self.len = 0;
            if let Some((l, r)) = self.rig.studio.next_block() {
                for (i, (a, b)) in l.iter().zip(r).enumerate() {
                    self.carry[2 * i] = *a;
                    self.carry[2 * i + 1] = *b;
                }
                self.len = 2 * l.len();
            }
            if self.len == 0 {
                self.carry[..2].fill(0.0);
                self.len = 2;
            }
        }
        self.at += 2;
        self.age += 1;
        (self.carry[self.at - 2], self.carry[self.at - 1])
    }
}

/// What the game sends its callback: a mixer command, or the mood for
/// the live themes.
pub enum Msg {
    Command(Command<Cue>),
    Mood(Mood),
}

/// The band is the mix Sonomorph's device runs (`output::Device`): the
/// mixer and the live themes in one callback, under one soft limit.
impl Mix for Band {
    type Command = Msg;

    fn apply(&mut self, msg: Msg) {
        match msg {
            Msg::Command(c) => Band::apply(self, c),
            Msg::Mood(m) => self.set_mood(m),
        }
    }

    fn render(&mut self, out: &mut [f32], channels: usize) {
        Band::render(self, out, channels);
    }
}

/// The game's output: the effects mixer and the live themes.
pub struct Band {
    mixer: Mixer<Cue>,
    config: MixerConfig,
    rate: u32,
    loader: Loader,
    passes: Vec<Pass>,
    /// A studio opened for a theme that has not started yet (it waits
    /// on a stinger).
    spare: Option<(Cue, Rig)>,
    /// The live theme asked for, waiting on a stinger or its studio.
    wanted: Option<Cue>,
    /// The live theme playing.
    current: Option<Cue>,
    /// Per `LIVE` cue: a studio is being opened.
    opening: [bool; LIVE.len()],
    /// Per `LIVE` cue: play the pre-rendered loop instead.
    off: [bool; LIVE.len()],
    now: usize,
    /// Frame until which a stinger holds the music.
    held_until: usize,
    /// `MusicLevel` and `Volume` as asked, and where their easing is now:
    /// the live passes follow them as the mixer's music does.
    level: f32,
    volume: f32,
    level_now: f32,
    mood: Mood,
}

fn live_index(cue: Cue) -> Option<usize> {
    LIVE.iter().position(|&c| c == cue)
}

fn crossfade_gain(level: f32) -> f32 {
    (level.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2).sin()
}

impl Band {
    /// A band at `rate` Hz. With `live` false every loop is the
    /// pre-rendered one, exactly as before live music.
    pub fn new(rate: u32, live: bool, loader: Loader) -> Self {
        let config = mixer_config();
        Self {
            mixer: Mixer::with_config(config, rate),
            config,
            rate,
            loader,
            passes: Vec::with_capacity(MAX_PASSES),
            spare: None,
            wanted: None,
            current: None,
            opening: [false; LIVE.len()],
            off: [!live; LIVE.len()],
            now: 0,
            held_until: 0,
            level: 1.0,
            volume: 1.0,
            level_now: 1.0,
            mood: Mood::default(),
        }
    }

    /// The output rate, in Hz.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// The live theme sounding, if any.
    pub fn live_cue(&self) -> Option<Cue> {
        self.current
    }

    /// The library the live themes share.
    pub fn library(&self) -> &Arc<Library> {
        self.loader.library()
    }

    pub fn set_mood(&mut self, mood: Mood) {
        self.mood = mood;
    }

    pub fn apply(&mut self, command: Command<Cue>) {
        match command {
            Command::Music(next) => return self.music(next),
            Command::MusicLevel(level) => self.level = level.clamp(0.0, 1.0),
            Command::Volume(volume) => self.volume = volume.clamp(0.0, 1.0),
            Command::Play { sound, .. } if sound.holds_music() => {
                self.held_until = self.held_until.max(self.now + self.frames_of(sound));
            }
            Command::CutHeld => {
                let cut = (self.config.cut_secs * self.rate as f32) as usize;
                self.held_until = self.held_until.min(self.now + cut);
            }
            _ => {}
        }
        self.mixer.apply(command);
    }

    /// Every loop pre-rendered from now on (the CPU guard's way out): the
    /// theme playing restarts from its loop.
    pub fn disable_live(&mut self) {
        for cue in LIVE {
            self.fall_back(cue);
        }
    }

    fn frames_of(&self, sound: Cue) -> usize {
        let (len, rate) = match sound.clip() {
            Clip::Qoa(bytes) => {
                QoaStream::new(bytes).map_or((0, 1), |q| (q.len(), q.sample_rate()))
            }
            Clip::MuLaw(bytes) => (bytes.len() as u32, self.config.sample_rate as u32),
        };
        (u64::from(len) * u64::from(self.rate) / u64::from(rate.max(1))) as usize
    }

    fn is_live(&self, cue: Cue) -> bool {
        live_index(cue).is_some_and(|i| !self.off[i])
    }

    fn music(&mut self, next: Option<Cue>) {
        let live = next.filter(|&c| self.is_live(c));
        if live.is_some() && (live == self.current || live == self.wanted) {
            return;
        }
        self.wanted = None;
        self.current = None;
        for p in &mut self.passes {
            p.target = 0.0;
        }
        // A spare for a theme that is over only holds memory.
        if self.spare.as_ref().is_some_and(|(c, _)| Some(*c) != live) {
            if let Some((_, rig)) = self.spare.take() {
                self.loader.retire(rig);
            }
        }
        match live {
            Some(cue) => {
                // The pre-rendered loop (if any) fades out as it always did.
                self.mixer.apply(Command::Music(None));
                self.wanted = Some(cue);
                self.fetch(cue);
            }
            None => self.mixer.apply(Command::Music(next)),
        }
    }

    fn fetch(&mut self, cue: Cue) {
        let Some(i) = live_index(cue) else { return };
        let have = matches!(&self.spare, Some((c, _)) if *c == cue);
        if !have && !self.opening[i] {
            self.opening[i] = true;
            self.loader.open(cue, self.rate);
        }
    }

    fn fall_back(&mut self, cue: Cue) {
        let Some(i) = live_index(cue) else { return };
        self.off[i] = true;
        if self.wanted == Some(cue) || self.current == Some(cue) {
            self.wanted = None;
            self.current = None;
            for p in &mut self.passes {
                p.target = 0.0;
            }
            self.mixer.apply(Command::Music(Some(cue)));
        }
    }

    /// Takes the studios the loader has finished, and starts what waits.
    fn poll(&mut self) {
        while let Some((cue, result)) = self.loader.poll() {
            if let Some(i) = live_index(cue) {
                self.opening[i] = false;
            }
            match result {
                Err(e) => {
                    eprintln!(
                        "megablast: live {}: {e}; playing its pre-rendered loop",
                        cue.name()
                    );
                    self.fall_back(cue);
                }
                Ok(rig) if self.wanted == Some(cue) || self.current == Some(cue) => {
                    if let Some((_, old)) = self.spare.replace((cue, rig)) {
                        self.loader.retire(old);
                    }
                }
                Ok(rig) => self.loader.retire(rig),
            }
        }
        if let Some(cue) = self.wanted.filter(|_| self.now >= self.held_until) {
            if let Some(rig) = self.take_spare(cue) {
                self.push(Pass::new(rig));
                self.wanted = None;
                self.current = Some(cue);
            }
        }
    }

    fn take_spare(&mut self, cue: Cue) -> Option<Rig> {
        match self.spare.take() {
            Some((c, rig)) if c == cue => Some(rig),
            other => {
                self.spare = other;
                None
            }
        }
    }

    fn push(&mut self, pass: Pass) {
        if self.passes.len() == MAX_PASSES {
            let old = self.passes.remove(0);
            self.loader.retire(old.rig);
        }
        self.passes.push(pass);
    }

    /// Fills `out` (interleaved, `channels` per frame) and advances.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        self.mixer.render(out, channels);
        let channels = channels.max(1);
        let frames = out.len() / channels;
        self.poll();
        if self.passes.is_empty() {
            self.now += frames;
            return;
        }
        for p in &mut self.passes {
            if p.mood != self.mood {
                p.rig.apply(&p.mood, &self.mood);
                p.mood = self.mood;
            }
        }
        let dt = 1.0 / self.rate as f32;
        let fade = dt / self.config.crossfade_secs;
        let ease = (dt * 6.0).min(1.0);
        let MixerConfig {
            music_gain, master, ..
        } = self.config;
        for frame in out[..frames * channels].chunks_mut(channels) {
            self.level_now += (self.level * self.volume - self.level_now) * ease;
            let (mut left, mut right) = (0.0f32, 0.0f32);
            for p in &mut self.passes {
                p.level = if p.level < p.target {
                    (p.level + fade).min(p.target)
                } else {
                    (p.level - fade).max(p.target)
                };
                let gain = crossfade_gain(p.level);
                let (l, r) = p.next();
                left += l * gain;
                right += r * gain;
            }
            let k = music_gain * self.level_now * master;
            // The mixer's output is tanh(master * its sum): adding under
            // the tanh keeps one soft limit over music and effects.
            let add =
                |y: &mut f32, x: f32| *y = (y.clamp(-0.999_999, 0.999_999).atanh() + x * k).tanh();
            match frame {
                [mono] => add(mono, (left + right) * 0.5),
                [a, b, ..] => {
                    add(a, left);
                    add(b, right);
                }
                [] => {}
            }
        }
        // A pass that has faded out is done; its studio is freed off the
        // audio thread.
        let mut i = 0;
        while i < self.passes.len() {
            let p = &self.passes[i];
            if p.target == 0.0 && p.level == 0.0 {
                let p = self.passes.remove(i);
                self.loader.retire(p.rig);
            } else {
                i += 1;
            }
        }
        self.now += frames;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn run(band: &mut Band, secs: f32) -> Vec<f32> {
        let mut all = Vec::new();
        let mut buf = vec![0.0f32; 2 * 800];
        for _ in 0..(secs * 60.0) as usize {
            band.render(&mut buf, 2);
            all.extend_from_slice(&buf);
        }
        all
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn a_live_theme_plays_follows_the_mood_and_repeats_itself() {
        let perform = |mood: Mood| {
            let mut band = Band::new(RATE, true, Loader::inline());
            band.apply(Command::Music(Some(Cue::Boss)));
            band.set_mood(mood);
            let out = run(&mut band, 3.0);
            assert_eq!(band.live_cue(), Some(Cue::Boss));
            out
        };
        let a = perform(Mood::default());
        assert!(rms(&a) > 0.01, "the boss theme sounds: {}", rms(&a));
        assert_eq!(a, perform(Mood::default()), "deterministic");
        let lifted = Mood {
            cents: 100.0,
            ..Mood::default()
        };
        let b = perform(lifted);
        let diff: Vec<f32> = a.iter().zip(&b).map(|(x, y)| x - y).collect();
        assert!(rms(&diff) > 0.1 * rms(&a), "a key change is heard");
    }

    /// A theme is one studio that loops: its pass is the pre-rendered
    /// loop's length to the frame, and no second studio is ever opened
    /// for a seam.
    #[test]
    fn a_theme_is_one_looping_studio_the_length_of_its_loop() {
        let mut band = Band::new(RATE, true, Loader::inline());
        band.apply(Command::Music(Some(Cue::Boss)));
        run(&mut band, 1.5);
        assert_eq!(band.passes.len(), 1);
        let studio = &band.passes[0].rig.studio;
        assert!(studio.is_loop());
        let Clip::Qoa(bytes) = Cue::Boss.clip() else {
            panic!("the boss theme is QOA")
        };
        let qoa = QoaStream::new(bytes).expect("decodes");
        assert_eq!(qoa.sample_rate(), RATE);
        assert_eq!(studio.length(), qoa.len() as usize);
        assert!(band.spare.is_none(), "nothing opened ahead");
    }

    #[test]
    fn a_stinger_holds_the_theme_and_a_change_fades_it() {
        let mut band = Band::new(RATE, true, Loader::inline());
        band.apply(Command::Play {
            sound: Cue::Warning,
            gain: 1.0,
            pan: 0.0,
            pitch: 1.0,
            duck: 0.0,
        });
        band.apply(Command::Music(Some(Cue::Boss)));
        run(&mut band, 0.5);
        assert!(band.passes.is_empty(), "the WARNING has the floor");
        band.apply(Command::CutHeld);
        run(&mut band, 0.2);
        assert_eq!(band.live_cue(), Some(Cue::Boss));
        band.apply(Command::Music(Some(Cue::Shop)));
        assert_eq!(band.live_cue(), None);
        run(&mut band, 1.5);
        assert!(band.passes.is_empty(), "faded out and dropped");
    }

    /// Every file a live rig reads is in the binary: the library reads
    /// nothing from disk, so a rig that opens here opens anywhere.
    #[test]
    fn the_binary_carries_every_file_the_live_rigs_read() {
        let library = library();
        for cue in LIVE {
            let path = rigs::score(cue).expect("a live cue has a score");
            assert!(rigs::file(Path::new(path)).is_some(), "{path}");
            library
                .warm(path)
                .unwrap_or_else(|e| panic!("{}: {e}", cue.name()));
        }
        assert!(rigs::file(Path::new("/no/such/file")).is_none());
        assert!(library.maps() > 0 && library.bytes() > 0, "{library:?}");
        // The themes share the orchestra: one copy, not one per theme.
        let one_theme = {
            let fresh = super::library();
            fresh.warm(rigs::score(Cue::Boss).unwrap()).unwrap();
            fresh.bytes()
        };
        assert!(
            library.bytes() < 2 * one_theme,
            "all four themes hold {} MB, the boss alone {} MB",
            library.bytes() >> 20,
            one_theme >> 20
        );
    }

    /// Once the library is warm, opening a theme is a parse: well under
    /// the half second a decode took.
    #[test]
    fn a_warm_theme_opens_without_a_decode() {
        let library = library();
        let cold = std::time::Instant::now();
        let a = Rig::open(Cue::Sector1, RATE, &library).unwrap();
        let cold = cold.elapsed();
        let (maps, bytes) = (library.maps(), library.bytes());
        let warm = std::time::Instant::now();
        let b = Rig::open(Cue::Sector1, RATE, &library).unwrap();
        let warm = warm.elapsed();
        assert_eq!(
            (library.maps(), library.bytes()),
            (maps, bytes),
            "nothing more decoded"
        );
        eprintln!("sector1: cold {cold:?}, warm {warm:?}, {} MB", bytes >> 20);
        assert!(warm < cold, "warm {warm:?} against cold {cold:?}");
        drop((a, b));
        assert_eq!(
            library.bytes(),
            bytes,
            "dropping studios frees nothing of the library's"
        );
    }

    #[test]
    fn the_device_loader_opens_off_the_render_path() {
        let mut band = Band::new(RATE, true, Loader::thread());
        band.apply(Command::Music(Some(Cue::Sector2)));
        let mut buf = vec![0.0f32; 2 * 480];
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while band.live_cue().is_none() {
            assert!(std::time::Instant::now() < deadline, "never started");
            band.render(&mut buf, 2);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        band.apply(Command::Music(None));
        run(&mut band, 1.5);
        assert!(band.passes.is_empty());
    }

    #[test]
    fn without_live_every_loop_is_pre_rendered() {
        let mut band = Band::new(RATE, false, Loader::inline());
        band.apply(Command::Music(Some(Cue::Sector1)));
        let out = run(&mut band, 2.0);
        assert!(band.passes.is_empty() && band.live_cue().is_none());
        assert!(rms(&out) > 0.01, "the QOA loop plays");
    }
}
