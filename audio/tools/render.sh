#!/usr/bin/env bash
# Render every Megablast cue and SFX source to 48 kHz 16-bit stereo WAV.
#   audio/tools/render.sh <out_dir> [name-filter]
# Needs sonomorph-render (features render,render-advanced): set
# SONOMORPH_RENDER, or SONOMORPH_DIR to a Sonomorph checkout to build it.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
audio=$(dirname "$here")
out=${1:?usage: render.sh <out_dir> [filter]}
filter=${2:-}
mkdir -p "$out/music" "$out/sfx"

if [[ -z "${SONOMORPH_RENDER:-}" ]]; then
  dir=${SONOMORPH_DIR:-}
  if [[ -z "$dir" ]]; then
    # The main checkout and every worktree sit next to sonomorph/ somewhere above.
    for d in "$audio/../../sonomorph" "$audio/../../../sonomorph"; do
      [[ -f "$d/Cargo.toml" ]] && dir=$(cd "$d" && pwd) && break
    done
  fi
  [[ -n "$dir" ]] || { echo "set SONOMORPH_DIR or SONOMORPH_RENDER" >&2; exit 2; }
  SONOMORPH_RENDER=${CARGO_TARGET_DIR:-$dir/target}/release/sonomorph-render
  [[ -x "$SONOMORPH_RENDER" ]] ||
    cargo build --release --manifest-path "$dir/Cargo.toml" --features render,render-advanced --bin sonomorph-render
fi
export SONOMORPH_RENDER

jobs=()
for s in "$audio"/music/*/*.score; do
  cue=$(basename "$(dirname "$s")")
  [[ "$(basename "$s" .score)" == "$cue" ]] || continue  # one entry score per cue
  jobs+=("$s|$out/music/$cue.wav")
done
for s in "$audio"/sfx/*.score; do
  jobs+=("$s|$out/sfx/$(basename "$s" .score).wav")
done

printf '%s\n' "${jobs[@]}" | grep -- "$filter" |
  xargs -P "$(nproc)" -I{} bash -c 'set -o pipefail; IFS="|" read -r s w <<<"{}"; "$SONOMORPH_RENDER" "$s" "$w" 2>&1 | sed "s|^|  |"'
