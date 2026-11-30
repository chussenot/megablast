# MEGABLAST — Music Production

Owner: Audio Director. Section 1 is the binding musical direction; the
composers and the sound engineer extend the later sections with the
workflow, the track inventory and the measured results.

Status legend: **[DONE]** rendered and verified, **[PARTIAL]**, **[PLANNED]**,
**[PROPOSAL]**.

---

## 1. Direction (Audio Director)

### 1.1 Identity: "prog-tronic"

Progressive-rock *writing* — riffs that develop, odd-meter sections, modal
harmony, real arrangement arcs, a recurring theme — performed by Sonomorph's
analog-style synths and drum machine, with the sampled orchestra's brass,
strings and timpani for scale at the title and the bosses.

- **Energetic, bright, forward.** Default to bright modes (Lydian,
  Mixolydian, Dorian). Darkness (Phrygian, diminished colour) is reserved for
  the bosses and defeat, so that it *means* something.
- **Composed, not looped.** A gameplay cue is a piece with sections (intro,
  A, B, odd-meter bridge, breakdown, climax) that evolves over ~2 minutes
  before it loops. No 8-bar block repeats unchanged; every repetition changes
  orchestration, register, rhythm or harmony.
- **Rhythm is the identity.** Every cue has a recognisable rhythmic cell; 7/8
  (2+2+3) and 5/4 sections give Megablast its prog fingerprint.
- **Leave room for the game.** The `electronic` bus already scoops the
  1.2 kHz mids: keep leads out of the 1–3 kHz band during busy gameplay
  passages so that weapon and hit SFX read through. Bass and kick carry
  momentum; the top end sparkles.

### 1.2 The Megablast motif (shared by every cue)

The motif is fixed by the director so that composers working in parallel
build one identity. In D Lydian (D E F# G# A B C#), beats = quarter notes:

| Beat | 0 | 0.5 | 1 | 2.5 | 3 | 3.5 |
|---|---|---|---|---|---|---|
| Pitch | D4 | E4 | A4 | G#4 | A4 | E5 |
| Length | 0.5 | 0.5 | 1.5 | 0.5 | 0.5 | 2.5 |
| Word | ME- | GA- | BLAST | (answer) | | → |

**Call** "D–E–A" (short-short-LONG, the name spoken), **answer**
"G#–A–E5" (the Lydian raised 4th turning up to the 9th). The raised fourth
(G#) is the sound of the journey: unresolved, futuristic, upward.

Required transformations (transpose freely to each cue's key):

| Cue | Transformation |
|---|---|
| Title | Full heroic statement (brass + lead), call and answer, harmonised in Lydian |
| Sector themes | Fragments and rhythmic displacements; the full statement arrives at each cue's climax |
| Boss | Phrygian-dominant twist: D–Eb–A / G#–A–Eb5, in 7/8 (2+2+3) |
| Game over | Slow, descending retrograde A–G#–E–D, unresolved, then a soft close |
| Victory | The answer finally *resolves*: D–E–A / **G**–A–D5 (G natural: Lydian tension resolved to major) |
| Shop | Relaxed, swung (written swing: 0.67/0.33), on keys |

### 1.3 Cue list and the game-state map

| # | Cue | Plays during | Form | Target length |
|---|---|---|---|---|
| 1 | `title` — *Megablast* | Title screen / attract mode | seamless loop | 1:15–1:30 |
| 2 | `sector1` — *Halo Drift* | Sector 1 | seamless loop | 2:00–2:30 |
| 3 | `sector2` — *Foundry Ward* | Sector 2 (the alternative arrangement: different meter, key, instrumentation and development of the motif) | seamless loop | 2:00–2:30 |
| 4 | `sector3` — *The Core* | Sector 3 (escalation) | seamless loop | 2:00–2:30 |
| 5 | `boss` — *Warden Protocol* | Every boss fight | seamless loop | 1:20–1:45 |
| 6 | `warning` | Boss WARNING (one-shot, music faded) | one-shot | 3–4 s |
| 7 | `clear` | Sector cleared / tally | one-shot | 5–8 s |
| 8 | `shop` — *Dockside* | Shop | seamless loop | 1:00–1:20 |
| 9 | `gameover` | Game over | one-shot | 7–10 s |
| 10 | `victory` | Final victory / ending | one-shot with tail | 30–45 s |

Required by the brief and covered: title (1), main gameplay (2),
alternative arrangement (3), escalation/boss (4–5), defeat (9), victory (10).
Justified additions: the shop is Megablast's signature calm between storms
(8); the boss warning and sector clear make the two biggest state changes
audible (6, 7).

### 1.4 Production targets

- Integrated loudness: loops −16 LUFS ±1; one-shots −17 LUFS ±1.5 (they sit
  over a faded bed). True peak ≤ −1.0 dBTP (the studio limiter is
  sample-peak: set `master limit=-1.5`).
- Loops render with `loop on`; the seam must be inaudible (no click, no
  level jump, no reverb gap).
- 48 kHz stereo. One-shots need a `tail` long enough for their reverb.
- Headroom over clipping everywhere; no audible pumping from the master.
- Every cue keeps within the studio's limits (48 instruments, 8 buses,
  6 aux returns, 256 voices).

### 1.5 Source, render, runtime: the separation

```
audio/music/<cue>/*.score, *.inc   editable Sonomorph sources (source of truth)
audio/sfx/*.score                  sound-effect sources
        │  build.rs (sonomorph render / render-advanced, cached by cargo)
        ▼
$OUT_DIR/audio/*.qoa | *.ulaw      rendered assets, never hand-edited
        │  include_bytes!
        ▼
src/audio/                          runtime: Sonomorph mixer, music state machine
scripts/render-previews.sh          offline WAV/MP3 previews + loudness report
```

(Section 5 records the final integration decision and its trade-offs.)
