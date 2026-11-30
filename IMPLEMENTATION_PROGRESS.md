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
| Gameplay | `wt/gameplay` | `src/game/**`, `src/levels.rs`, `src/events.rs`, `src/main.rs` (input), autopilot/simbot upkeep | [IN PROGRESS] — §15 step 0 done (`g0-contract`) |
| Visual | `wt/visual` | `src/render/**`, `assets/fonts/**`, render scenes | [IN PROGRESS] |
| Soundtrack | `wt/music` | `audio/music/**`, `audio/sfx/**`, `audio/tools/**` | [IN PROGRESS] — title + SFX done |
| Audio integration | `wt/audio` | `build.rs`, `src/audio/**`, Cargo audio deps, CI audio deps, `docs/AUDIO.md` | [IN PROGRESS] |
| QA / balance | in the gameplay lane, then cross-lane | `PLAYTEST_REPORT.md` | [PLANNED] |

## 2. Completed work (verified)

| What | Evidence |
|---|---|
| Phase A audit of both repositories: sim, renderer, Sonomorph studio and runtime, baseline playtest | Reports in the session scratchpad; findings summarised in `REDESIGN.md` §0 |
| Creative direction | `REDESIGN.md` |
| Gameplay spec, independently critiqued twice and revised (arithmetic re-derived) | `GAMEPLAY_DESIGN.md` §17 review log |
| Art direction, independently critiqued twice and revised | `ART_DIRECTION.md` §10 review log |
| Music direction, motif and cue list | `MUSIC_PRODUCTION.md` §1 |
| Studio tooling: lib/bin split, deterministic autopilot (3 skills), `simbot` metrics, offscreen `snapshot` PNGs, `--autoplay` live playtests under Xvfb | `docs/TOOLING.md`; 119 tests; independent review fixed 5 defects |
| Toolchain parity with CI (rustc 1.100.1) and a clippy fix for the new lint | PR #2 green |
| Builds cached across worktrees with mise + mr-boxington | 2nd check into a fresh target: 1 s, 214 cache hits (31 s cold) |
| Soundtrack foundation: palette, motif patterns, `analyze.py` / `scorelint.py` / `render-previews.sh`, title theme (1:18, −15.9 LUFS, −1.4 dBTP, clean seam), 33 SFX | `wt/music` commit `19bcbe7` |
| Gameplay contract frozen: `GameEvent`, view structs, states, `Input`, telemetry | `wt/gameplay` `e49eade` (`g0-contract`), `docs/CONTRACT.md`, `tests/contract.rs` |

## 3. Remaining work

See beads for live status. In order of the redesign priorities:

1. Gameplay §15 steps 1–14 (v1 fixes, state machine, combat core, roster,
   bullets, waves, S1 slice, economy, S2/S3, bosses, tally, coverage), then an
   adversarial review and a full balance pass.
2. Renderer per `ART_DIRECTION.md` §8 steps 0–10, then visual QA.
3. Remaining cues (sector themes, bosses, shop, clear, game over, victory),
   music-director review, revisions.
4. Audio integration, headless playthrough capture, Sonomorph proposals.
5. Cross-lane integration, full-game playtests, `PLAYTEST_REPORT.md`,
   release candidate.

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

## 5. Known limitations (current)

- `pact` (file leases) is not installed in this environment; ownership is
  enforced by worktree assignment instead.
- Beads' Dolt data is local to this session (the remote has no
  `refs/dolt/data`); no Dolt sync was performed.
