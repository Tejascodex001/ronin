"""The answer holds the total, the average, the best city and its amount (whole rupees are fine)."""
import json, re, sys
from pathlib import Path

WANT = {"total": 7095802.50, "average order": 7095802.50 / 88, "best city's amount": 1943954.00}


def check(work, answer):
    found = [float(n.replace(",", "")) for n in re.findall(r"\d[\d,]*(?:\.\d+)?", answer)]
    for what, value in WANT.items():
        if not any(abs(n - value) <= 1 for n in found):
            return f"the {what} should be {value:.2f}; the answer has {found[:8]}"
    if "mumbai" not in answer.lower():
        return "the best city is Mumbai, the answer does not name it"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or "all figures right"}))
