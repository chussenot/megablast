# Splash

Before the title screen the game plays the Bash Games logo, the studio's mark:
an animated logo on black, with its sting. It lasts 4.5 seconds. Any key or a
mouse click skips it, and that press does nothing else: it is not also the key
that starts a game. It is the same splash Arkanoid and Polyfall open with.

| Piece | Where | What it does |
| --- | --- | --- |
| The frames | `assets/splash/` | The logo's SVG, unmodified, and its frames packed (see its README) |
| `Pack`, `Player`, `Timeline`, `Splash` | `src/splash.rs` | Reads the pack, rebuilds the frames and keeps time |
| `SplashGpu`, `present` | `src/render/splash.rs` | Draws a frame whole and centered on the window, black around it |
| `SplashRun` | `src/main.rs` | Starts it, skips it on a key or a click, then hands over to the title |
| The sting | `audio/music/logo/logo.score` | `Cue::Logo`, timed to the picture; it holds the music, and a skip cuts it |

The game does not tick while the splash plays, so the title and its music start
when it ends. With REDUCED effects (the setting, or `MEGABLAST_REDUCE_MOTION=1`)
the finished logo shows still for 1.5 seconds. `MEGABLAST_SPLASH=off` (or `0`)
starts at the title, and `--autoplay` runs never show it. A pack that cannot be
read, or a frame that cannot be decoded, ends the splash with a note on
standard error: nothing here may stop the game from starting.
