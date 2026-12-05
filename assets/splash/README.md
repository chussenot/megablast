# The opening splash

`bash-games-logo.svg` is the Bash Games logo, the studio's mark, as its owner
supplied it, kept unmodified as the source of the frames.

`bash-games-logo.frames` is what the game embeds and plays (`src/splash.rs`,
`src/render/splash.rs`, docs/SPLASH.md): the SVG drawn by a browser at
1280×720, one frame every 25.4 ms for 4.5 s, each stored as the PNG of its
difference from the frame before, plus the last frame whole.

Both files are copies of Arkanoid's `assets/splash/`. To change the logo,
regenerate the pack there (its README has the commands) and copy it here;
`the_shipped_pack_rebuilds_the_finished_logo` in `src/splash.rs` checks it.
The sting, `audio/music/logo/logo.score`, is Arkanoid's studio sting and is
timed to these frames.
