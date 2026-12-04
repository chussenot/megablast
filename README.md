# Megablast

A vertical-scrolling shoot-'em-up with wave-based enemies and an
upgrade shop between levels, built in Rust with `wgpu`.

_Inspired by Xenon 2 Megablast._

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
rendering, so gameplay stays deterministic regardless of frame rate
and the renderer just interpolates between ticks. Enemy encounters are
driven by a per-level wave script — spawn triggers keyed to scroll
position rather than hand-placed timers — so a level's difficulty
curve lives as data, not code. Between levels, credits earned from
enemy drops are spent in a shop that upgrades weapons, drones, and
survivability, giving runs a persistent economy on top of the
moment-to-moment action.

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

The soundtrack and effects are Sonomorph scores under `audio/`, rendered
by `build.rs` (a C compiler and, on Linux, `libasound2-dev` are needed).
`cargo build --no-default-features` builds a silent game without either;
`MEGABLAST_MUTE=1` silences a normal build. See
[docs/AUDIO.md](docs/AUDIO.md).

## Studio tooling

Headless instruments for playing and looking at the game without a
keyboard or monitor -- an autopilot bot, `simbot` (balance metrics),
`snapshot` (offscreen PNGs from the real renderer) and live autoplay
recordings under Xvfb: see [docs/TOOLING.md](docs/TOOLING.md).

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
