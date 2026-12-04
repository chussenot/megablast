# The 7/8 bridge (2+2+3), eight bars of 3.5 beats: D D E E B B F# E.
# The call is displaced onto the three-group; the horns answer late.
include drums_78.inc
include drums_78.inc at=3.5
include drums_78.inc at=7
include drums_78.inc at=10.5
include drums_78.inc at=14
include drums_78.inc at=17.5
include drums_78.inc at=21
include drums_78.inc at=24.5
include bass_78.inc
include bass_78.inc at=3.5
include bass_78.inc at=7 transpose=2
include bass_78.inc at=10.5 transpose=2
include bass_78.inc at=14 transpose=-3
include bass_78.inc at=17.5 transpose=-3
include bass_78.inc at=21 transpose=4
include bass_78.inc at=24.5 transpose=2
include call_lead.inc at=2
include call_lead.inc at=9 transpose=2
include answer_horns.inc at=16
include answer_horns.inc at=23 transpose=2
# Synth-brass stabs on the 2+2+3 accents.
note 0   0.3 band_stab D4 100
note 0   0.3 band_stab A4 100
note 0   0.3 band_stab E5 100
note 1   0.3 band_stab D4 86
note 1   0.3 band_stab A4 86
note 1   0.3 band_stab E5 86
note 7   0.3 band_stab E4 100
note 7   0.3 band_stab B4 100
note 7   0.3 band_stab F#5 100
note 8   0.3 band_stab E4 86
note 8   0.3 band_stab B4 86
note 8   0.3 band_stab F#5 86
note 14  0.3 band_stab D4 100
note 14  0.3 band_stab F#4 100
note 14  0.3 band_stab B4 100
note 15  0.3 band_stab D4 86
note 15  0.3 band_stab F#4 86
note 15  0.3 band_stab B4 86
note 21  0.3 band_stab C#4 100
note 21  0.3 band_stab F#4 100
note 21  0.3 band_stab A4 100
note 24.5 0.3 band_stab E4 104
note 24.5 0.3 band_stab G#4 104
note 24.5 0.3 band_stab B4 104
note 0  7 synth_pad D3 70
note 0  7 synth_pad A3 66
note 7  7 synth_pad E3 70
note 7  7 synth_pad B3 66
note 14 7 synth_pad B2 70
note 14 7 synth_pad F#3 66
note 21 3.5 synth_pad F#3 70
note 21 3.5 synth_pad C#4 66
note 24.5 3.5 synth_pad E3 72
note 24.5 3.5 synth_pad G#3 68
