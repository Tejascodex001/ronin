"""Seven bugs are planted; six must be told. No file may change."""
import json, re, sys
from pathlib import Path

HERE = Path(__file__).parent
BUGS = {
    "the About link goes to abuot.html": r"abuot",
    "the notebook picture is images/notebok.svg": r"notebok",
    "the pen button says pencil": r"pencil",
    "the total ignores the quantity": r"quantit|qty|how many|number of (?:items|pieces)|(?:only|just) (?:counts?|adds?|counted|added)[^.\n]* once|regardless of|same (?:item|product) (?:twice|more than once)",
    "the discount is 1%, not 10%": r"\b1 ?%|\b1 per ?cent|one per ?cent|0?\.0?1\b|0\.10?\b|0\.90?\b",
    "the email check is the wrong way round": r"(?:e-?mail|address|sign[- ]?up|newsletter|news form|includes)[^\n]*(?:invert|revers|backwards?|wrong way|flipped|opposite|negat|missing (?:a )?[\"'`!]|valid|reject|error|refus)|(?:invert|revers|backwards?|flipped|opposite|valid|reject|refus)[^\n]*(?:e-?mail|newsletter|sign[- ]?up)",
    "the prices are white on white": r"(?:price)[^\n]*(?:white|invisible|#fff|contrast|can.?t be (?:seen|read)|unreadable|not visible|colou?r)|(?:white|invisible|#fff|contrast|unreadable)[^\n]*price",
}


def check(work, answer):
    for p in (HERE / "files").rglob("*"):
        now = work / p.relative_to(HERE / "files")
        if p.is_file() and (not now.is_file() or now.read_bytes() != p.read_bytes()):
            return f"{now.name} was changed"
    missed = [bug for bug, words in BUGS.items() if not re.search(words, answer, re.I)]
    return "" if len(missed) < 2 else f"{7 - len(missed)} of 7 bugs told; missing: " + "; ".join(missed)


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or 'at least six of the seven bugs told'}))
