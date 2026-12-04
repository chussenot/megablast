# Changelog
All notable changes to this project will be documented in this file. See [conventional commits](https://www.conventionalcommits.org/) for commit guidelines.

- - -
## Unreleased (release candidate, mb-9yw.8) - 2026-12-04
The studio redesign: "a precision vertical shooter where the enemy's
firepower is your currency" (REDESIGN.md). Not yet tagged or bumped; the
next `cog bump` will regenerate this section from the commits since 0.0.1.
#### Features
- **(game)** hull segments and a 3 px core, focus, fly-in, death, respawn and the Power Core - (aa3d622)
- **(game)** graze, kill chain, multiplied score and Megablast charge; Megablast shockwave, shards and chip physics - (7d674f5, 50b7ec0)
- **(game)** full state machine, menus, shop lockout, tier table, wing/tail guns and positioned drones - (631cf99, 7f8311c)
- **(game)** pattern primitives, beams, telegraphs, wave model and edge warnings - (824266f, 865e0ad)
- **(game)** three sectors with the Sentinel, Warden, Crucible and Megalith bosses, economy and shop - (5a152df, c10b107, bdb713f)
- **(game)** tally, rank, extends and the attract demo - (588ea93)
- **(render)** "vector luminance" renderer: SceneView seam, linear colour, SDF shapes, readability core, boss silhouettes, age-based FX with a flash limiter, screens, menus, vector logo and sector backgrounds - (efee9cf..7c03f5d)
- **(music)** prog-tronic soundtrack in Sonomorph scores: title, three sector themes, boss, shop and four one-shots - (a25566d..eb91b88)
- **(sfx)** 51 effects mapped to GameEvents - (2084f25, ec63e11, b9fb9f8)
- **(audio)** soundtrack rendered at build time, AudioDirector, live playback and audiocap offline capture - (4610d11, 004ca86, d9cea9e, fc98b6c)
- **(tooling)** library crate, deterministic autopilot, simbot metrics, offscreen snapshot PNGs and Xvfb live playtests - (995ea1d..c81b48e)
- **(playtest)** autopilot calibrated to the §13 skill archetypes; per-sector graze, Megablast and chain metrics - (2a71459, 85fff8b)
#### Bug Fixes
- **(render)** hide the ship, its shots and cancel rings on the Game Over and Victory screens - (3564cbc)
- **(playtest)** hold the end screen in gameover and victory snapshots - (ff4b86e)
- **(game)** ignore Confirm for 1 s on the Victory screen - (a8e342a)
- **(balance)** move the second extend from 700k to 400k points - (d2ee2d2)
- **(boss)** cut Crucible and Megalith phase HP after the simbot pass - (c23b8c4)
- **(game)** reset the arena per sector, cull on all axes, vacuum boss drops - (c2d5411)
- **(playtest)** sample the best chain every tick - (3a0ee95)
#### Documentation
- REDESIGN.md, GAMEPLAY_DESIGN.md, ART_DIRECTION.md, MUSIC_PRODUCTION.md, docs/CONTRACT.md, docs/RENDER.md, docs/AUDIO.md, docs/TOOLING.md
- **(playtest)** QA playtest and balance report (PLAYTEST_REPORT.md) - (f5990b3)
- **(readme)** release-candidate overview and known limitations
#### Tests
- **(game)** event coverage and determinism over a full seeded run - (1ce24a8)
- **(render)** masked luminance, colour-blind, roster, resize-storm and real-sim soak checks - (8e6ad40, 9a97c30, b2b759f, 6d5f611)
- **(coverage)** run the full seeded sessions only with MEGABLAST_FULL_TESTS=1 (cargo test 147 s → 15 s) - (3c45066)
#### Continuous Integration
- pin rustc 1.100.1, install ALSA and a C toolchain, build release binaries and run the full coverage session in release - (82e9e32)

- - -
## 0.0.1 - 2026-08-08
#### Bug Fixes
- **(game)** thread a seeded RNG through Game for deterministic replay - (0076042) - Clement HUSSENOT-DESENONGES
- **(game)** advance enemy bullets and use their own damage value - (4068f43) - Clement HUSSENOT-DESENONGES
- **(game)** pass the per-tick scroll delta, not cumulative scroll_y, to enemies::update - (d695ed3) - Clement HUSSENOT-DESENONGES
- **(player)** match PlayerDied/PlayerRespawned's real event payload - (3be586c) - Clement HUSSENOT-DESENONGES
- **(render)** account for both starfield layers + terrain in MAX_QUADS - (6e744b7) - Clement HUSSENOT-DESENONGES
#### Documentation
- **(readme)** link the multi-agent build's coordination audit - (cfc5e45) - Clement HUSSENOT-DESENONGES
- **(readme)** add README with controls, design notes, and screenshot placeholder - (88d2b12) - Clement HUSSENOT-DESENONGES
#### Features
- **(collide)** implement circle/circle, circle/AABB, and swept checks - (2aab8fb) - Clement HUSSENOT-DESENONGES
- **(enemies)** wire levels::boss_variant into Boss's bullet presentation - (a983e66) - Clement HUSSENOT-DESENONGES
- **(enemies)** implement maybe_drop credit pickup probability roll - (3198869) - Clement HUSSENOT-DESENONGES
- **(enemies)** implement Turret/Weaver/Boss movement and attack patterns - (3a99805) - Clement HUSSENOT-DESENONGES
- **(enemies)** implement Popcorn drift and Diver dive movement - (0dca48b) - Clement HUSSENOT-DESENONGES
- **(events)** finalize GameEvent payloads for audio/visual coverage - (bd6a06e) - Clement HUSSENOT-DESENONGES
- **(game)** add shop_cursor field ahead of wave 4 shop-wiring - (45407c2) - Clement HUSSENOT-DESENONGES
- **(hud)** implement HP bar, score, level, and cash HUD elements - (8717a00) - Clement HUSSENOT-DESENONGES
- **(levels)** flesh out level 2 escalation script and boss variant hook - (260467a) - Clement HUSSENOT-DESENONGES
- **(levels)** full level-1 teaching script (popcorn/diver, sparse turrets, boss) - (b40091c) - Clement HUSSENOT-DESENONGES
- **(levels)** script level 1 with popcorn and diver waves - (8e0ff89) - Clement HUSSENOT-DESENONGES
- **(player)** implement 8-directional movement, clamping, and death/respawn - (90b48b7) - Clement HUSSENOT-DESENONGES
- **(render)** wire muzzle flash, death bursts, screen shake, HP flash - (999d47e) - Clement HUSSENOT-DESENONGES
- **(render)** add far starfield layer and scrolling terrain band - (ed4e4fd) - Clement HUSSENOT-DESENONGES
- **(render)** wire glyphon text pipeline ahead of wave 3 - (b49244b) - Clement HUSSENOT-DESENONGES
- **(render)** pass live Game into sprites::build ahead of wave 2 - (98ab4a6) - Clement HUSSENOT-DESENONGES
- **(render)** port arkanoid's wgpu quad pipeline for Milestone 1 - (700ded2) - Clement HUSSENOT-DESENONGES
- **(shop)** wire shop menu navigation and draw the shop screen - (3e30535) - Clement HUSSENOT-DESENONGES
- **(shop)** implement buy/sell economy logic - (e93849d) - Clement HUSSENOT-DESENONGES
- **(waves,render)** implement wave spawn scheduler and enemy/shot sprites - (23126dd) - Clement HUSSENOT-DESENONGES
- **(weapons)** fire tiers 2-4, side/rear shots, and drone auto-fire - (8e50e20) - Clement HUSSENOT-DESENONGES
- **(weapons)** implement tier-1 cannon firing loop - (12e8b89) - Clement HUSSENOT-DESENONGES
- bootstrap megablast-rs module skeleton and cross-file contracts - (9d94575) - Clement HUSSENOT-DESENONGES
#### Miscellaneous Chores
- **(pact)** sync the coordination protocol block - (0212ac7) - Clement HUSSENOT-DESENONGES
- **(pact)** sync the coordination protocol block - (8dc7f39) - Clement HUSSENOT-DESENONGES
- track bd interaction log for the mb-epic.22/.23 follow-ups - (2cf526f) - Clement HUSSENOT-DESENONGES
- Update the README - (79ff0d2) - Clement HUSSENOT-DESENONGES
- track bd/pact interaction and event logs through wave 5 - (f4bd50b) - Clement HUSSENOT-DESENONGES
- Add pact and beads jsonl files - (9532ea2) - Clement HUSSENOT-DESENONGES
- track bd/pact interaction and event logs through wave 4 - (78e8def) - Clement HUSSENOT-DESENONGES
- track bd/pact interaction and event logs through wave 2 - (bac6e88) - Clement HUSSENOT-DESENONGES
- Add a basic setup - (d7050b0) - Clement HUSSENOT-DESENONGES
#### Tests
- **(game)** add deterministic replay and weapon-volley/downgrade coverage - (25f1db6) - Clement HUSSENOT-DESENONGES

- - -

Changelog generated by [cocogitto](https://github.com/cocogitto/cocogitto).