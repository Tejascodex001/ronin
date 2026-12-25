"""All six real changes are told."""
import json, re, sys
from pathlib import Path

WORDS = {"one": "1", "two": "2", "three": "3", "five": "5", "eight": "8", "fifteen": "15", "forty-five": "45", "first": "1st", "fifth": "5th"}
CHANGES = {
    "the parking space is gone": [r"parking"],
    "the rent is due on the 1st, not the 5th": [r"\b1st\b", r"\b5th\b"],
    "the rent rises by 8 percent, not 5": [r"\b8(?:\.0)? ?(?:%|per ?cent)", r"\b5(?:\.0)?(?: ?(?:%|per ?cent)|\W+(?:\w+\W+){0,2}8\b)"],
    "the deposit comes back in 45 days, not 15": [r"\b45\b", r"\b15\b"],
    "the tenant pays repairs up to 5,000": [r"repair", r"\b5,?000\b"],
    "the tenant now has three months' notice": [r"notice|terminat|leav|end(?:ing)? (?:of )?the contract", r"\b3[- ]months?"],
}


def check(work, answer):
    text = re.sub(r"[*_`]", "", answer.lower())
    text = re.sub(r"\b(" + "|".join(WORDS) + r")\b", lambda m: WORDS[m[1]], text)
    missed = [what for what, parts in CHANGES.items() if not all(re.search(p, text) for p in parts)]
    return "not told: " + "; ".join(missed) if missed else ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or 'all six changes told'}))
