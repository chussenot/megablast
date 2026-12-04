#!/usr/bin/env bash
# Render every cue and SFX to WAV previews, lint the sources and write a
# loudness/peak/seam report. Output goes to audio/previews/ (untracked).
#   scripts/render-previews.sh [name-filter]
# Env: SONOMORPH_DIR (a Sonomorph checkout) or SONOMORPH_RENDER (the binary).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
out=${PREVIEW_DIR:-$root/audio/previews}
python3 "$root/audio/tools/lint.py"
"$root/audio/tools/render.sh" "$out" "${1:-}"
shopt -s nullglob
wavs=("$out"/music/*.wav "$out"/sfx/*.wav)
uv run --quiet --no-project --with numpy python3 "$root/audio/tools/measure.py" "${wavs[@]}" | tee "$out/report.md"
