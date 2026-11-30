#!/usr/bin/env bash
# Live playtest of the REAL windowed game on a headless box: runs the
# release build under Xvfb + a software Vulkan driver (lavapipe) with the
# autopilot driving (`megablast --autoplay`), records an MP4 of the window
# with ffmpeg x11grab, optionally extracts screenshots from it, and exits
# cleanly (the game quits itself via --exit-after and prints the fps it
# achieved). See docs/TOOLING.md.
#
# usage: scripts/playtest-live.sh [-t SECONDS] [-s SEED] [-k SKILL] [-o DIR]
#                                 [-r FPS] [-f MAXFPS] [-e EVERY] [-n]
#   -t SECONDS  recording length (default 30)
#   -s SEED     game/bot seed (default 1)
#   -k SKILL    novice | average | expert (default expert)
#   -o DIR      output directory (default playtest-out)
#   -r FPS      capture frame rate (default 30)
#   -f MAXFPS   cap the game's render rate (default 60; 0 = uncapped). Xvfb
#               has no vsync, and the renderer's juice timers assume ~60 fps
#   -e EVERY    also write a PNG screenshot every EVERY seconds (default: off)
#   -n          don't build; use the existing release binary
#
# Honors CARGO_TARGET_DIR and VK_DRIVER_FILES (defaults to lavapipe when
# present). Outputs: DIR/playtest.mp4, DIR/game.log (fps line at the end),
# DIR/shot_NNN.png with -e.
set -euo pipefail

DURATION=30
SEED=1
SKILL=expert
OUT=playtest-out
FPS=30
MAXFPS=60
EVERY=0
BUILD=1
while getopts "t:s:k:o:r:f:e:nh" opt; do
    case "$opt" in
        t) DURATION=$OPTARG ;;
        s) SEED=$OPTARG ;;
        k) SKILL=$OPTARG ;;
        o) OUT=$OPTARG ;;
        r) FPS=$OPTARG ;;
        f) MAXFPS=$OPTARG ;;
        e) EVERY=$OPTARG ;;
        n) BUILD=0 ;;
        h) sed -n '2,/^set /{/^#/p}' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) exit 2 ;;
    esac
done
# Validate before starting anything: bash arithmetic on "-t 2.5" fails
# half-way through, after Xvfb is already up.
whole() { [[ $2 =~ ^[0-9]+$ ]] || { echo "playtest-live: $1 needs a whole number, got '$2'" >&2; exit 2; }; }
whole -t "$DURATION"
whole -s "$SEED"
whole -r "$FPS"
whole -e "$EVERY"
[[ $MAXFPS =~ ^[0-9]+([.][0-9]+)?$ ]] || { echo "playtest-live: -f needs a number, got '$MAXFPS'" >&2; exit 2; }
(( DURATION > 0 && FPS > 0 )) || { echo "playtest-live: -t and -r must be at least 1" >&2; exit 2; }

ROOT=$(cd "$(dirname "$0")/.." && pwd)
TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}
BIN=$TARGET_DIR/release/megablast
WIDTH=600
HEIGHT=800

for tool in Xvfb xdotool ffmpeg; do
    command -v "$tool" >/dev/null || { echo "playtest-live: '$tool' not found" >&2; exit 1; }
done
LVP=/usr/share/vulkan/icd.d/lvp_icd.json
if [[ -z "${VK_DRIVER_FILES:-}" && -f $LVP ]]; then
    export VK_DRIVER_FILES=$LVP
fi

if [[ $BUILD == 1 ]]; then
    (cd "$ROOT" && cargo build --release --bin megablast)
fi
[[ -x $BIN ]] || { echo "playtest-live: no binary at $BIN" >&2; exit 1; }
mkdir -p "$OUT"

# First free X display number from :99 up.
DISPLAY_NUM=99
while [[ -e /tmp/.X11-unix/X$DISPLAY_NUM || -e /tmp/.X$DISPLAY_NUM-lock ]]; do
    DISPLAY_NUM=$((DISPLAY_NUM + 1))
done
export DISPLAY=:$DISPLAY_NUM

XVFB_PID=""
GAME_PID=""
FFMPEG_PID=""
cleanup() {
    for pid in $FFMPEG_PID $GAME_PID $XVFB_PID; do
        kill "$pid" 2>/dev/null || true
    done
    wait 2>/dev/null || true
}
trap cleanup EXIT INT TERM

Xvfb "$DISPLAY" -screen 0 "${WIDTH}x${HEIGHT}x24" -nolisten tcp >"$OUT/xvfb.log" 2>&1 &
XVFB_PID=$!
for _ in $(seq 50); do
    xdotool getdisplaygeometry >/dev/null 2>&1 && break
    sleep 0.1
done

# The game outlives the recording by a few seconds so ffmpeg never grabs
# a vanished window, then exits on its own and prints its fps line.
"$BIN" --autoplay --seed "$SEED" --skill "$SKILL" --exit-after "$((DURATION + 3))" \
    --max-fps "$MAXFPS" >"$OUT/game.log" 2>&1 &
GAME_PID=$!

WID=""
for _ in $(seq 100); do
    WID=$(xdotool search --onlyvisible --name '^megablast$' 2>/dev/null | head -n1 || true)
    [[ -n $WID ]] && break
    kill -0 "$GAME_PID" 2>/dev/null || { cat "$OUT/game.log" >&2; exit 1; }
    sleep 0.1
done
[[ -n $WID ]] || { echo "playtest-live: game window never appeared" >&2; exit 1; }
# No window manager under Xvfb: pin the window to the capture origin.
xdotool windowmove "$WID" 0 0 >/dev/null 2>&1 || true

echo "playtest-live: recording ${DURATION}s of seed=$SEED skill=$SKILL max-fps=$MAXFPS on $DISPLAY -> $OUT/playtest.mp4"
ffmpeg -hide_banner -loglevel error -y \
    -f x11grab -draw_mouse 0 -framerate "$FPS" -video_size "${WIDTH}x${HEIGHT}" -i "$DISPLAY+0,0" \
    -t "$DURATION" -c:v libx264 -preset veryfast -pix_fmt yuv420p "$OUT/playtest.mp4" \
    </dev/null &
FFMPEG_PID=$!
wait "$FFMPEG_PID"
FFMPEG_PID=""

wait "$GAME_PID" || true
GAME_PID=""

if [[ $EVERY != 0 ]]; then
    ffmpeg -hide_banner -loglevel error -y -i "$OUT/playtest.mp4" \
        -vf "fps=1/$EVERY" "$OUT/shot_%03d.png"
fi

echo "playtest-live: done"
tail -n1 "$OUT/game.log"
ls -l "$OUT"
