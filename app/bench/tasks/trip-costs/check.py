"""Five right balances, and who pays the most."""
import csv, json, re, sys
from pathlib import Path

WANT = {"anu": 5320.00, "bilal": 920.00, "chitra": -1230.00, "dev": -580.00, "esha": -4430.00}


def table(path):
    with open(path, newline="", encoding="utf-8-sig") as f:
        return [[cell.strip() for cell in row] for row in csv.reader(f) if any(cell.strip() for cell in row)]


def check(work, answer):
    if not (work / "balances.csv").is_file():
        return "there is no balances.csv"
    head, *rows = table(work / "balances.csv") or [[]]
    if [h.lower() for h in head] != ["name", "balance"]:
        return f"the columns are {head}"
    if sorted(r[0].lower() for r in rows) != sorted(WANT):
        return f"the names are {[r[0] for r in rows]}"
    for name, value in rows:
        if not re.fullmatch(r"[+\-\u2212]?\d[\d,]*\.\d\d", value):
            return f"{value!r} is not an amount with two decimals"
        if abs(float(value.replace(",", "").replace("\u2212", "-")) - WANT[name.lower()]) > 0.011:
            return f"{name} has {value}, should be {WANT[name.lower()]:.2f}"
    if not re.search(r"\besha\b|\byou\b", answer, re.I):
        return "the answer does not say that Esha pays the most"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or 'all balances right'}))
