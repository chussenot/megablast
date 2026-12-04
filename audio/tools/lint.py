#!/usr/bin/env python3
"""Lint the Megablast .score sources against MUSIC_PRODUCTION.md §1.

    python3 audio/tools/lint.py [--sonomorph <checkout>]

Expands every cue's and effect's includes (as the studio does: at= and
transpose= add up) and checks: every cue of §1.3 exists; loops say
`loop on`, one-shots give a `tail`; the master limits at -1.5; the studio's
limits (48 instruments, 8 buses, 6 aux returns, 64 tempo changes);
every note names a declared instrument; and, in the gameplay loops, no
melodic voice (lead, glass, brass, high strings, keys) sits in the 1-3 kHz
lane (B5..F#7) the SFX read through.
Stdlib only. Exits 1 on an error; warnings do not fail.
"""
import os
import re
import sys
from pathlib import Path

AUDIO = Path(__file__).resolve().parent.parent
CUES = ["title", "sector1", "sector2", "sector3", "boss", "warning",
        "clear", "shop", "gameover", "victory"]
LOOPS = {"title", "sector1", "sector2", "sector3", "boss", "shop"}
GAMEPLAY = {"sector1", "sector2", "sector3", "boss"}
LANE = (83, 102)  # MIDI B5..F#7: fundamentals 988 Hz..2.96 kHz
# The voices that carry tunes: leads, glass, the brass and the high strings.
MELODIC = re.compile(r"lead|glass|trumpets|horns|strings_high|clav|piano")
NAMES = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}


def pitch(tok):
    m = re.fullmatch(r"([A-G])([#b]?)(-?\d)", tok)
    if not m:
        return float(tok)
    acc = {"#": 1, "b": -1, "": 0}[m.group(2)]
    return 12 * (int(m.group(3)) + 1) + NAMES[m.group(1)] + acc


def expand(path, library, at=0.0, tr=0.0, depth=0, out=None):
    out = [] if out is None else out
    if depth > 4:
        raise ValueError(f"{path}: includes nest deeper than 4")
    for n, raw in enumerate(Path(path).read_text().splitlines(), 1):
        line = re.sub(r"(^|\s)#.*", "", raw).strip()  # `#` inside a word is a sharp
        if not line:
            continue
        tok = line.split()
        where = f"{path}:{n}"
        if tok[0] == "include":
            ref = tok[1]
            sub = Path(library, ref[len("@library/"):]) if ref.startswith("@library/") else Path(path).parent / ref
            kw = dict(t.split("=", 1) for t in tok[2:])
            expand(sub, library, at + float(kw.get("at", 0)), tr + float(kw.get("transpose", 0)), depth + 1, out)
        elif tok[0] == "note":
            out.append(("note", where, at + float(tok[1]), float(tok[2]), tok[3], pitch(tok[4]) + tr))
        else:
            out.append((tok[0], where, tok))
    return out


def lint(score, library, kind):
    errors, warnings = [], []
    lines = expand(score, library)
    cmds = [l for l in lines if l[0] != "note"]
    insts = [l[2][1] for l in cmds if l[0] == "inst"]
    counts = {k: sum(1 for l in cmds if l[0] == k) for k in ("inst", "bus", "aux", "tempo")}
    for k, cap in (("inst", 48), ("bus", 8), ("aux", 6), ("tempo", 64)):
        if counts[k] > cap:
            errors.append(f"{counts[k]} {k} lines, the studio allows {cap}")
    masters = [l for l in cmds if l[0] == "master"]
    limits = [t for l in masters for t in l[2] if t.startswith("limit=")]
    if not limits or limits[-1] != "limit=-1.5":
        errors.append("the master must end on limit=-1.5")
    has = {l[0] for l in cmds} | {" ".join(l[2][:2]) for l in cmds if l[0] == "loop"}
    if kind in LOOPS:
        if "loop on" not in has:
            errors.append("a loop cue needs `loop on`")
    elif "tail" not in has:
        errors.append("a one-shot needs a `tail` for its reverb")
    if "length" not in has:
        errors.append("no `length`")
    declared = set(insts)
    for l in lines:
        if l[0] != "note":
            continue
        _, where, beat, dur, inst, p = l
        if inst not in declared:
            errors.append(f"{where}: undeclared instrument {inst}")
        if kind in GAMEPLAY and MELODIC.search(inst) and LANE[0] <= p <= LANE[1]:
            warnings.append(f"{where}: {inst} at MIDI {p:g} sits in the 1-3 kHz SFX lane")
    return errors, warnings


def main():
    args = sys.argv[1:]
    library = Path(args[args.index("--sonomorph") + 1] if "--sonomorph" in args
                   else os.environ.get("SONOMORPH_DIR", AUDIO / "../../sonomorph"), "library")
    if not library.is_dir():
        library = AUDIO.parent.parent.parent / "sonomorph" / "library"
    if not library.is_dir():
        sys.exit("lint: set SONOMORPH_DIR to a Sonomorph checkout")
    jobs = [(AUDIO / "music" / c / f"{c}.score", c) for c in CUES]
    jobs += [(p, "sfx") for p in sorted((AUDIO / "sfx").glob("*.score"))]
    bad = 0
    for path, kind in jobs:
        if not path.exists():
            print(f"ERROR {path.relative_to(AUDIO)}: missing")
            bad += 1
            continue
        try:
            errors, warnings = lint(path, library, kind)
        except (OSError, ValueError) as e:
            errors, warnings = [str(e)], []
        for w in warnings:
            print(f"warn  {path.relative_to(AUDIO)}: {w}")
        for e in errors:
            print(f"ERROR {path.relative_to(AUDIO)}: {e}")
        bad += bool(errors)
    print(f"lint: {len(jobs)} scores, {bad} with errors")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
