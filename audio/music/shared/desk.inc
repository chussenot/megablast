# Megablast desk: the library's spaces and buses, with the master ceiling
# the production targets ask for (MUSIC_PRODUCTION.md §1.4). The studio's
# limiter is sample-peak; -1.5 leaves room for inter-sample overs.
# A cue sets its level after this with its own `master gain=`.
include @library/instruments/desk.inc
master comp=-16:1.6:0.03:0.35 limit=-1.5
