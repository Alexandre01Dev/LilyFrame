"""The rules of a fight, written in Froglet and called by a program: python3 examples/rules.py"""

import random
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))  # (Not needed once the package is installed.)

import lilyframe

with lilyframe.Script.open(HERE.parents[1] / "examples" / "rules.flet") as rules:
    rules.define("random", random.randrange)
    for level in range(3):
        print("level", rules.get("level"), "strikes:", [rules.call("strike", 10, 3)["damage"] for _ in range(8)])
        rules.call("levelUp")
