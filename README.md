# Megablast

A precision vertical shooter where the enemy's firepower is your currency.
Built in Rust with `wgpu`; inspired by Xenon 2 Megablast.

You fly into the storm because the storm pays. Skimming past bullets
(grazing) charges your **Megablast**; detonating it turns every bullet on
screen into credits; credits buy the build (cannon tiers, wing and tail
guns, drones, repairs) that lets you fly deeper into the next storm. A run
is three sectors, about ten minutes: Halo Drift, Foundry Ward and The Core,
each ending in a multi-phase boss (the Warden, the Crucible, the Megalith),
with a shop between them. You have a tiny 3 px core, three hull segments
per ship and a focus mode for threading dense patterns.

## Screenshots

Captured from the real renderer with the `snapshot` tool, while the autopilot plays.

| | | |
|:-:|:-:|:-:|
| ![Title screen](docs/screenshots/title.png) | ![Sector 1, Halo Drift](docs/screenshots/sector1.png) | ![The Warden, sector 1 boss](docs/screenshots/warden.png) |
| **Title** | **Sector 1: Halo Drift** | **Boss: the Warden** |
| ![Sector 2, Foundry Ward](docs/screenshots/sector2.png) | ![Sector 3, The Core](docs/screenshots/sector3.png) | ![The shop between sectors](docs/screenshots/shop.png) |
| **Sector 2: Foundry Ward** | **Sector 3: The Core** | **Shop** |

## Controls

- **Arrow keys or WASD** — move in 8 directions
- **Z, J or Space** (hold) — fire
- **Shift or L** (hold) — focus: slower, tighter fire, drones shield you
- **X or K** — Megablast: cancels the bullets on screen into credits
- **P or Escape** — pause
- **Enter** to confirm in menus, **Backspace** to go back (hold it in the shop to sell)

## Design notes

The simulation runs on a fixed 120 Hz timestep, fully decoupled from
rendering, so gameplay is deterministic for a seed and the renderer just
interpolates between ticks. Sectors are scripted as data (waves keyed to
scroll position, bosses as phase timelines), and the renderer draws only
from a `SceneView` copied out of the sim. The design documents:

- [REDESIGN.md](REDESIGN.md): identity, pillars and the creative contract
- [GAMEPLAY_DESIGN.md](GAMEPLAY_DESIGN.md): mechanics, roster, bosses, economy and balance targets (§13)
- [ART_DIRECTION.md](ART_DIRECTION.md): the "vector luminance" style and readability rules
- [MUSIC_PRODUCTION.md](MUSIC_PRODUCTION.md): soundtrack direction, cue list and measurements
- [docs/CONTRACT.md](docs/CONTRACT.md): the sim contract and every deviation from the design
- [docs/RENDER.md](docs/RENDER.md), [docs/AUDIO.md](docs/AUDIO.md), [docs/TOOLING.md](docs/TOOLING.md): how each part is built
- [PLAYTEST_REPORT.md](PLAYTEST_REPORT.md): the QA and balance pass, measured
- [IMPLEMENTATION_PROGRESS.md](IMPLEMENTATION_PROGRESS.md): workstreams and the decision log

## Building

Use the mise tasks (`mise tasks` lists them all):

```bash
mise run run          # play the game
mise run dev          # run and restart on source changes
mise run test         # tests (no window or GPU needed)
mise run check        # lint + tests, as CI runs them; run before a commit
mise run build        # optimised megablast, simbot and snapshot binaries
mise run simbot -- --runs 20 --skill expert   # headless balance metrics
mise run snapshot -- --scenario boss --out shots
mise run playtest -- -t 30 -e 5               # record the autopilot under Xvfb
```

Plain Cargo works too (`cargo run --release`). The toolchain is rustc
1.100.1, as in CI.

## Audio

The soundtrack (ten cues around one motif) and 51 effects are
[Sonomorph](https://github.com/chussenot/sonomorph) scores under `audio/`,
rendered at build time by `build.rs` (a C compiler and, on Linux,
`libasound2-dev` are needed). Music follows the game state (sector themes,
boss, shop, stingers).
`cargo build --no-default-features` builds a silent game without either;
`MEGABLAST_MUTE=1` silences a normal build. See
[docs/AUDIO.md](docs/AUDIO.md).

The game opens with the Bash Games splash (any key skips it;
`MEGABLAST_SPLASH=off` turns it off): see [docs/SPLASH.md](docs/SPLASH.md).

## Studio tooling

Headless instruments for playing and looking at the game without a
keyboard or monitor: an autopilot bot with three skill levels, `simbot`
(balance metrics over many seeded runs), `snapshot` (offscreen PNGs from
the real renderer), `audiocap` (offline audio capture of a seeded run) and
live autoplay recordings under Xvfb. See [docs/TOOLING.md](docs/TOOLING.md),
which also lists the environment variables for the long tests.

## Known limitations

This is a release candidate. What it has not been checked against:

- **No ear listening pass on the audio.** The soundtrack and effects are
  measured (loudness, true peak, seams, cue order in a full run), not yet
  reviewed by listening.
- **No live Xvfb playtest** of the release candidate (the build box has no
  Xvfb); visuals are checked with offscreen `snapshot` captures.
- **Two balance targets are not met, and are design calls**: novices do not
  survive sector 2 (0% against 25%), and the average bot reaches Victory in
  25% of runs against 35–45%. A narrower Megalith Meridian pillar was tried
  and made it worse (PLAYTEST_REPORT.md).
- **Graze, Megablast and credit volumes are about half the design model**
  (GAMEPLAY_DESIGN.md §6.3 / §13) with the bot. Whether the model or the
  bot is off needs a human playtest.
- **Music does not adapt live** to the fight's intensity yet; it changes
  per game state. Tracked as follow-up bead `mb-9yw.9`.
- **Sonomorph changes** the soundtrack would benefit from are proposals,
  not done (MUSIC_PRODUCTION.md §6).

## How this was built

Implemented from a written spec by 20 coordinating agents across 5
sequential waves, using git worktrees, `pact` (file leases +
messaging), and `bd` (issue tracking). Retrospective, including where
the coordination held and where it didn't:
[Megablast Coordination Audit](https://claude.ai/code/artifact/818d328c-9e06-48f6-aae6-841e823d31a0).

## Fonts

Bundled under the SIL Open Font License 1.1 (licences in `assets/fonts/`):
Orbitron (The Orbitron Project Authors), Share Tech Mono (Carrois Type
Design) and Chakra Petch (The Chakra Petch Project Authors).
