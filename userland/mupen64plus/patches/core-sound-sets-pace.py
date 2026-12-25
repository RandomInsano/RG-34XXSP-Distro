#!/usr/bin/env python3
"""Let the sound set the speed of the game. Usage: core-sound-sets-pace.py main.c

The core's speed limit and the sound plugin (AUDIO_SYNC) both held the game to real time, each by its own clock.
The limit never let the game run ahead, so the sound buffer could not fill up again after a slow picture and ran
empty 4-7 times in 23 s of Perfect Dark. Now the limit is 10% above real time: sound decides, and the limit only
catches games that play no sound at the moment.
"""
import sys

path = sys.argv[1]
s = open(path).read()
old = "    const double AdjustedLimit = VILimitMilliseconds * SpeedFactorMultiple;\n"
new = "    const double AdjustedLimit = VILimitMilliseconds * SpeedFactorMultiple / 1.10; /* sound sets the pace */\n"
if new in s:
    sys.exit(0)
if s.count(old) != 1:
    sys.exit("core-sound-sets-pace: main.c looks different, not patched")
open(path, "w").write(s.replace(old, new))
