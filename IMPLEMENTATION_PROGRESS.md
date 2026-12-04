# MEGABLAST — Implementation Progress

Owner: Studio Director. Updated at every integration. Status legend:
**[DONE]** merged and verified, **[IN PROGRESS]**, **[PLANNED]**,
**[DEFERRED]** (deliberately out of this release candidate).

Task tracking lives in beads (`bd list`, epic `mb-9yw`); this file is the
human-readable summary and the decision log.

---

## 1. Workstreams and ownership

Parallel work runs in separate git worktrees with disjoint file ownership; the
director merges into `claude/megablast-studio-redesign-082942` and opens one
PR per integrated increment.

| Lane | Worktree / branch | Owns | Status |
|---|---|---|---|
| Direction & design | main checkout | `REDESIGN.md`, `GAMEPLAY_DESIGN.md`, `ART_DIRECTION.md`, `MUSIC_PRODUCTION.md` §1 | [DONE] (PRs #1, #3, #4) |
| Studio tooling | `wt/tooling` (merged, removed) | `src/playtest/**`, `src/bin/**`, `scripts/**`, `docs/TOOLING.md` | [DONE] (PR #2) |
| Gameplay | `wt/gameplay` (merged) | `src/game/**`, `src/levels.rs`, `src/events.rs`, `src/main.rs` (input), autopilot/simbot upkeep | [DONE] — §15 steps 0–14 |
| Visual | `wt/visual` (merged) | `src/render/**`, `assets/fonts/**`, render scenes | [DONE] — ART §8 steps 0–10 |
| Soundtrack | `wt/music` (merged) | `audio/music/**`, `audio/sfx/**`, `audio/tools/**` | [DONE] — 10 cues, 51 effects |
| Audio integration | `wt/audio` (merged) | `build.rs`, `src/audio/**`, Cargo audio deps, CI audio deps, `docs/AUDIO.md` | [DONE] |
| QA / balance | `wt/qa` (merged) | `PLAYTEST_REPORT.md`, autopilot fidelity | [DONE] (mb-9yw.7) |
| Release candidate | `wt/rc` | CI, README, CHANGELOG, this file, RC polish fixes | [DONE] (mb-9yw.8) |

## 2. Completed work (verified)

| What | Evidence |
|---|---|
| Phase A audit of both repositories: sim, renderer, Sonomorph studio and runtime, baseline playtest | Reports in the session scratchpad; findings summarised in `REDESIGN.md` §0 |
| Creative direction | `REDESIGN.md` |
| Gameplay spec, independently critiqued twice and revised (arithmetic re-derived) | `GAMEPLAY_DESIGN.md` §17 review log |
| Art direction, independently critiqued twice and revised | `ART_DIRECTION.md` §10 review log |
| Music direction, motif and cue list | `MUSIC_PRODUCTION.md` §1 |
| Studio tooling: lib/bin split, deterministic autopilot (3 skills), `simbot` metrics, offscreen `snapshot` PNGs, `--autoplay` live playtests under Xvfb | `docs/TOOLING.md`; independent review fixed 5 defects |
| Toolchain parity with CI (rustc 1.100.1) and a clippy fix for the new lint | PR #2 green |
| Builds cached across worktrees with mise + mr-boxington | 2nd check into a fresh target: 1 s, 214 cache hits (31 s cold) |
| Soundtrack foundation: palette, motif patterns, `analyze.py` / `scorelint.py` / `render-previews.sh`, title theme (1:18, −15.9 LUFS, −1.4 dBTP, clean seam), 33 SFX | `wt/music` commit `19bcbe7` |
| Gameplay contract frozen: `GameEvent`, view structs, states, `Input`, telemetry | `wt/gameplay` `e49eade` (`g0-contract`), `docs/CONTRACT.md`, `tests/contract.rs` |
| Gameplay §15 steps 1–14: hull and 3 px core, focus, state machine and menus, graze / chain / Megablast, pattern primitives and beams, waves, three sectors, Sentinel / Warden / Crucible / Megalith, economy and shop, tally, rank, extends, attract demo, event coverage | `docs/CONTRACT.md` (18 deviations), `tests/coverage.rs`, `tests/contract.rs` |
| Renderer per ART §8 steps 0–10: SceneView seam, linear colour, SDF shapes, readability core, roster and boss silhouettes, age-based FX with flash limiter, screens and logo, sector backgrounds, resize storm and real-sim soak | `docs/RENDER.md`, `tests/render_gpu.rs` (skips without a GPU) |
| Soundtrack: 10 cues (title, three sectors, boss, shop, four one-shots) and 51 effects, all measured against the loudness / peak / seam targets | `MUSIC_PRODUCTION.md` §3–4 |
| Audio integration: build-time render, AudioDirector state machine, live playback, `audiocap`; a full seeded run fires every transition and stinger, -18.4 LUFS, -2.0 dBTP | `docs/AUDIO.md`, `PLAYTEST_REPORT.md` "Audio" |
| QA and balance pass: autopilot calibrated to §13, extend at 400k, Victory-skip and metric bugs fixed; 40 runs per skill | `PLAYTEST_REPORT.md` |
| Release candidate: end-screen render fix, end-screen snapshots, Meridian experiment (rejected), `cargo test` 147 s → 15 s, CI pinned to rustc 1.100.1 with release build and full coverage | `CHANGELOG.md`, `.github/workflows/ci.yml`, `docs/TOOLING.md` |

## 3. Remaining work

None inside this release candidate. Follow-ups are in beads and in §5:
live adaptive music (`mb-9yw.9`), a human playtest to settle the balance
calls, and an ear listening pass on the audio.

## 4. Decision log

| Date | Decision | Why |
|---|---|---|
| 2026-11-30 | Identity: "a precision vertical shooter where the enemy's firepower is your currency"; the Megablast bullet-cancel → credits → shop loop is the signature | Gives every system one purpose; keeps the shop (Megablast's v1 signature) at the centre |
| 2026-11-30 | Hull segments + 3 px core replace the 100 HP bar | Hits must matter; HP hid invisible bullets |
| 2026-11-30 | Three sectors (~10:40 of average play) instead of two levels | A complete arc with escalation; inside the 10–12 min target |
| 2026-11-30 | Attract mode runs the autopilot, not a recorded-input replay | Replays desync on every balance change |
| 2026-11-30 | "Vector luminance" art direction; white reserved for lethal cores and power | Identity + bullet readability |
| 2026-11-30 | One render pipeline, ≤ 6 draw calls (was ≤ 3) | Two text layers keep text under bullets |
| 2026-11-30 | EFFECTS FULL/REDUCED comfort setting; title-screen notice, no boot screen | Photosensitivity without friction |
| 2026-11-30 | `src/main.rs` owned by gameplay; art and audio submit separate diffs | Three lanes touch it |
| 2026-11-30 | Music rendered at build time by `build.rs` (scores are the only committed source), runtime `advanced::Output`, default-on `audio` feature | Committed QOA would add 30–40 MB to git history per re-render |
| 2026-11-30 | Prog-tronic soundtrack with one fixed motif; G# (Lydian) resolves to G only at victory | Coherence across parallel composers; a musical narrative |
| 2026-11-30 | Builds through mise + mr-boxington | Shared compile cache for 4+ worktrees on a 4-CPU box |
| 2026-11-30 | Never run `bd init` in this repo | It auto-committed instruction-file changes and set `core.hooksPath`; reverted |
| 2026-12 | Contract deviations 1–16 (all additive to §14): hint timer, EFFECTS setting, flow constants in `game::flow`, damage in `game::damage`, telegraph prims, `Boss::spawn`, collection line, tally, attract as a flag rather than a state, `state_hash` | Recorded one by one in `docs/CONTRACT.md` |
| 2026-12 | Crucible phase HP ×0.8, Megalith ×0.6 (CONTRACT deviation 17) | Boss fights ran long in simbot; re-checked with the corrected bot and kept |
| 2026-12 | The autopilot dodges with the 3 px core plus a per-skill margin, seeks grazes, plans across walls and models beams; `prediction` is the one calibrated knob, fitted on sector 1 only | It played a skill tier wider than the human it models (PLAYTEST_REPORT.md) |
| 2026-12 | Second extend 700k → 400k (CONTRACT deviation 18) | The average never reached 700k, leaving the §13 hull budget a ship short; average Victory 5% → 25% |
| 2026-12 | Live music (mb-9yw.9): the sector and boss themes open their own `.score` in Sonomorph's live studio and the game moves cutoff (bullets), drum buses (chain), orchestra/bass (last hull) and pitch (boss phase); one pass per studio, the next opened before the seam; the game runs its own cpal stream to sum mixer and studio; QOA loops are the fallback (`MEGABLAST_LIVE=0`, open failure, callback load > 60 %) | The live studio does not loop or sequence, and the themes are through-composed: the score as its own rig plays exactly the composition; docs/AUDIO.md "Live music" |
| 2026-12 | Victory ignores Confirm for 1.0 s | Mashing Fire skipped the final tally |
| 2026-12 | Megalith Meridian pillar stays 300 px (260 px measured and rejected) | Average Victory 25% → 22.5% |
| 2026-12 | Novice S2 survival and average Victory below §13 left as design calls | Per-sector hull hits are on target; further data changes trade one target for another |
| 2026-12 | Ship, shots and cancel rings hidden on Game Over / Victory | They drew over the rank badge and froze behind the text |
| 2026-12 | The autopilot keeps confirming through end screens; `snapshot` holds them | Live autoplay and audiocap roll into a new run; end-screen snapshots stay useful |
| 2026-12 | Full-length coverage sessions run with `MEGABLAST_FULL_TESTS=1`, in release in CI | `cargo test` took 147 s, 121 s of it in one test |
| 2026-12 | CI pins rustc 1.100.1 | The version the repo is linted with; floating stable can add lints |
| 2026-12 | No version bump or tag for the RC | `cog bump` would regenerate the changelog and tag; that is a release decision |

## 5. Known limitations (release candidate)

The player-facing list is in README.md "Known limitations".

- **No ear listening pass on the audio.** Everything is measured
  (loudness, true peak, seams, cue order over a full run), nothing was
  listened to.
- **No Xvfb live playtest** of the release candidate: this box has no
  Xvfb. Visuals were checked with offscreen `snapshot` captures.
- **Novice S2 survival (0% against 25%) and average Victory (25% against
  35–45%) are design calls.** The novice targets do not add up under the
  hull rules; the Meridian lever made the average worse
  (PLAYTEST_REPORT.md "Remaining gaps").
- **Graze, Megablast, credit and score volumes are about half of §6.3 /
  §13 with the bot.** Whether the model overestimates humans or the bot
  under-plays them needs a human playtest; until then §6.3's ±15% check is
  unverified, and the expert never affords T4 (boss fights 10–30% long).
- **Live adaptive music** (intensity layers following the fight) is a
  follow-up, bead `mb-9yw.9`; music currently changes per game state.
- **Sonomorph proposals** in MUSIC_PRODUCTION.md §6 are not implemented.
- About 1.6 expert S3 hits per run are attributed `unknown` by simbot.
- `pact` (file leases) was not installed in every environment; ownership
  was enforced by worktree assignment instead. Beads' Dolt data is local
  (no Dolt sync was performed).
