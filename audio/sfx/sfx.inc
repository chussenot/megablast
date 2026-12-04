# The SFX palette: the desk, the library's synths and drum machine, and
# effect voices on their own `sfx` bus (no 1.2 kHz scoop: effects own the
# 1-3 kHz lane the music leaves them). SFX scores run at 60 bpm, so a
# beat is a second.
include ../music/shared/desk.inc
include @library/instruments/electronic.inc
include @library/instruments/drumkit.inc
bus sfx gain=0 hpf=40 comp=-10:2.5:0.002:0.08

# A laser: square falling two octaves in 60 ms.
inst fx_zap   synth bus=sfx gain=-8 send=room:-20 wave=square filter=lp cutoff=5200 res=0.2 pitchenv=24 pitchtime=0.06 attack=0.0005 decay=0.07 sustain=0 release=0.03
# A shot: a band-passed saw chirp, very short; the note sets its colour.
inst fx_pew   synth bus=sfx gain=-8 wave=saw filter=bp cutoff=1800 res=0.3 keytrack=1 pitchenv=12 pitchtime=0.035 attack=0.0005 decay=0.045 sustain=0 release=0.02
# Debris: noise through a low-pass that snaps shut; the note sets brightness.
inst fx_noise synth bus=sfx gain=-6 send=room:-14 wave=noise filter=lp cutoff=2600 res=0.1 keytrack=1 fenv=2.5 fattack=0.001 fdecay=0.18 fsustain=0 frelease=0.1 attack=0.0005 decay=0.3 sustain=0 release=0.15
# A detonation's body: a driven sine dropping two octaves.
inst fx_boom  synth bus=sfx gain=-4 send=room:-16 wave=sine sub=0.3 pitchenv=24 pitchtime=0.12 drive=0.45 attack=0.001 decay=0.55 sustain=0 release=0.25
# A UI blip: a short triangle.
inst fx_blip  synth bus=sfx gain=-8 send=room:-22 wave=triangle attack=0.001 decay=0.07 sustain=0 release=0.03
# A chime for rewards: two sines, a little detuned, ringing into the hall.
inst fx_bell  synth bus=sfx gain=-9 send=hall:-14 wave=sine stack=2 detune=4 attack=0.001 decay=0.55 sustain=0 release=0.35
# A held tone for alarms and refusals: a narrow pulse.
inst fx_tone  synth bus=sfx gain=-12 wave=pulse pw=0.3 filter=lp cutoff=3200 attack=0.002 decay=0.1 sustain=0.7 release=0.04
# A sweep for charges and risers, moved with `ramp fx_sweep.pitch`.
inst fx_sweep synth bus=sfx gain=-12 send=room:-14 wave=saw stack=3 detune=10 spread=0.4 filter=lp cutoff=1600 res=0.35 keytrack=0.6 attack=0.01 decay=0.1 sustain=0.9 release=0.12
# A whoosh: band-passed noise, a breath.
inst fx_air   synth bus=sfx gain=-8 wave=noise filter=bp cutoff=3500 res=0.45 keytrack=0 attack=0.004 decay=0.06 sustain=0 release=0.05
