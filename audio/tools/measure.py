#!/usr/bin/env python3
"""Measure rendered Megablast audio against MUSIC_PRODUCTION.md §1.4.

    uv run --no-project --with numpy audio/tools/measure.py [--profile] <wav>...

Per file: length, integrated loudness (LUFS) and true peak (dBTP) from
ffmpeg's ebur128 (ITU-R BS.1770-4), sample-peak clipping, the loop seam
(sample jump and level step across the wrap) and the spectral balance by
band (dB re the whole), with the 1-3 kHz "SFX lane" the leads keep out of.
Prints a markdown table; exits 1 when anything misses its target.
"""
import re
import subprocess
import sys
import wave
from pathlib import Path

import numpy as np

LOOPS = {"title", "sector1", "sector2", "sector3", "boss", "shop"}
# Target lengths in seconds (MUSIC_PRODUCTION.md §1.3).
LENGTHS = {
    "title": (75, 90), "sector1": (120, 150), "sector2": (120, 150),
    "sector3": (120, 150), "boss": (80, 105), "warning": (3, 4),
    "clear": (5, 8), "shop": (60, 80), "gameover": (7, 10),
    "victory": (30, 45),
}
# A one-shot is judged on its audible length (to -40 dB under its peak),
# allowing this much reverb decay past the form.
DECAY = 1.5
BANDS = [(20, 250), (250, 1000), (1000, 3000), (3000, 10000), (10000, 24000)]
TP_MAX = -1.0
PROFILE = "--profile" in sys.argv


def ebur128(path):
    err = subprocess.run(
        ["ffmpeg", "-hide_banner", "-nostats", "-v", "verbose", "-i", str(path), "-af",
         "apad=whole_dur=1,ebur128=peak=true:framelog=verbose", "-f", "null", "-"],
        capture_output=True, text=True, check=True).stderr
    summary = err[err.rfind("Summary:"):]
    i = float(re.search(r"I:\s+(-?[\d.]+|-inf)", summary).group(1))
    tp = float(re.search(r"Peak:\s+(-?[\d.]+|-inf)", summary).group(1))
    frames = re.findall(r"t:\s*([\d.]+).*?M:\s*(-?[\d.]+)\s+S:\s*(-?[\d.]+)", err)
    moments = [float(m) for _, m, _ in frames]
    if PROFILE:  # short-term loudness every 4 s: the cue's arc, at a glance
        print(f"{path}: " + " ".join(f"{float(t):.0f}s:{float(s):.0f}" for t, _, s in frames
                                     if abs(float(t) / 4 - round(float(t) / 4)) < 0.0125))
    return i, tp, max(moments) if moments else float("-inf")


def read(path):
    with wave.open(str(path)) as w:
        rate, ch = w.getframerate(), w.getnchannels()
        x = np.frombuffer(w.readframes(w.getnframes()), dtype="<i2")
    return rate, x.reshape(-1, ch).astype(np.float64) / 32768.0


def db(v):
    return 10 * np.log10(max(v, 1e-20))


def seam(x, rate):
    """The wrap, last frame -> first: the jump against the piece's own
    99.9th-percentile step, and the level step between the last and the
    first second (shorter windows measure the downbeat, not the seam)."""
    jump = np.abs(x[0] - x[-1]).max()
    steps = np.abs(np.diff(x, axis=0)).max(axis=1)
    typical = np.percentile(steps, 99.9)
    n = rate
    level = db(np.mean(x[:n] ** 2)) - db(np.mean(x[-n:] ** 2))
    return jump / max(typical, 1e-9), level


def bands(x, rate):
    mono = x.mean(axis=1)
    size = 8192
    frames = len(mono) // size
    if frames == 0:
        mono = np.pad(mono, (0, size - len(mono)))
        frames = 1
    win = np.hanning(size)
    spec = np.zeros(size // 2 + 1)
    for f in range(frames):
        spec += np.abs(np.fft.rfft(mono[f * size:(f + 1) * size] * win)) ** 2
    freqs = np.fft.rfftfreq(size, 1 / rate)
    total = spec.sum()
    return [db(spec[(freqs >= lo) & (freqs < hi)].sum() / total) for lo, hi in BANDS]


def main(paths):
    rows, failed = [], 0
    for p in map(Path, paths):
        kind = "sfx" if p.parent.name == "sfx" else "music"
        name = p.stem
        rate, x = read(p)
        length = len(x) / rate
        i, tp, mmax = ebur128(p)
        clips = int((np.abs(x) >= 32767 / 32768).sum())
        notes = []
        if kind == "music" and name in LOOPS:
            target, tol = -16.0, 1.0
            ratio, step = seam(x, rate)
            seam_s = f"{ratio:.2f}x / {step:+.1f} dB"
            if ratio > 1.0:
                notes.append("seam click")
            if abs(step) > 3:
                notes.append("seam level step")
        else:
            target, tol = -17.0, 1.5
            seam_s = "-"
        # Integrated loudness needs 400 ms blocks: a shorter effect is judged
        # by its loudest momentary block (padded with silence to 1 s). A blip
        # too short to reach -17 under the ceiling passes when it is
        # peak-normalised instead (true peak within 1.5 dB of the ceiling).
        loud = i if length >= 1.0 else mmax
        peak_normalised = kind == "sfx" and loud < target - tol and -2.5 <= tp <= TP_MAX
        if abs(loud - target) > tol and not peak_normalised:
            notes.append(f"loudness {loud:+.1f} vs {target:.0f}±{tol}")
        if tp > TP_MAX:
            notes.append(f"true peak {tp:+.1f}")
        if clips:
            notes.append(f"{clips} clipped")
        if kind == "music" and name in LENGTHS:
            lo, hi = LENGTHS[name]
            if name not in LOOPS:
                env = np.abs(x).max(axis=1)
                length = (np.nonzero(env > env.max() * 0.01)[0][-1] + 1) / rate
                hi += DECAY
            if not lo <= length <= hi:
                notes.append(f"length outside {lo}-{hi} s")
        b = bands(x, rate)
        failed += bool(notes)
        rows.append(f"| {kind}/{name} | {int(length // 60)}:{length % 60:05.2f} | "
                    f"{loud:.1f}{'' if length >= 1.0 else ' (M)'} | {tp:.1f} | {seam_s} | "
                    + " / ".join(f"{v:.0f}" for v in b)
                    + f" | {('PASS (peak)' if peak_normalised else 'PASS') if not notes else 'FAIL: ' + '; '.join(notes)} |")
    print("| Cue | Length | LUFS | dBTP | Seam (jump / level) | Bands dB <250/1k/3k/10k/>10k | Verdict |")
    print("|---|---|---|---|---|---|---|")
    print("\n".join(rows))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main([a for a in sys.argv[1:] if a != "--profile"]))
