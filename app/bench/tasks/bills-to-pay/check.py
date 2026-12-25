"""What is open for each supplier, the sum, and who comes first."""
import json, re, sys
from pathlib import Path

WANT = {"Aqua Office": 3810.00, "BrightPrint": 12750.00, "City Power": 3104.60, "Sparkle Cleaning": 5400.00, "everything together": 25064.60}


def numbers(text):
    return [float(n.replace(",", "")) for n in re.findall(r"\d[\d,]*(?:\.\d+)?", text)]


def check(work, answer):
    found = numbers(answer)
    for what, value in WANT.items():
        if not any(abs(n - value) < 0.01 for n in found):
            return f"{what} should be {value:.2f}; the answer has {found[:12]}"
    first = re.findall(r"pay first\W*(.*)", answer, re.I)
    if not first:
        return "there is no line \"Pay first: ...\""
    if not re.search(r"bright\s?print", first[-1], re.I):
        return f"BrightPrint is due first (9 January), the answer says {first[-1]!r}"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or 'all amounts right, BrightPrint first'}))
