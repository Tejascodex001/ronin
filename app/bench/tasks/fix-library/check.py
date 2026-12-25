"""The visible tests still pass unchanged, and so do hidden ones for every rule in the README."""
import json, subprocess, sys
from pathlib import Path

HERE = Path(__file__).parent
HIDDEN = r"""
from datetime import date as d
import library as L

def same(what, got, want):
    if got != want: print(f"{what}: got {got!r}, should be {want!r}"); raise SystemExit

def refuses(what, *a):
    try: L.renew(*a)
    except ValueError: return
    print(what + ": no ValueError"); raise SystemExit

H = {d(2026, 3, 16), d(2026, 3, 17)}
same("due on a normal day", L.due_date(d(2026, 3, 3)), d(2026, 3, 17))
same("due on a Sunday followed by two holidays", L.due_date(d(2026, 3, 1), H), d(2026, 3, 18))
same("due on a holiday before a Sunday", L.due_date(d(2026, 2, 28), {d(2026, 3, 14)}), d(2026, 3, 16))
same("late days over a Sunday and two holidays", L.late_days(d(2026, 3, 13), d(2026, 3, 19), H), 3)
same("late days when returned early", L.late_days(d(2026, 3, 13), d(2026, 3, 2)), 0)
same("fine for 3 late days", L.fine(d(2026, 3, 9), d(2026, 3, 12)), 0)
same("fine for 5 late days", L.fine(d(2026, 3, 9), d(2026, 3, 14)), 10)
same("holidays in the fine", L.fine(d(2026, 3, 13), d(2026, 3, 19), H), 0)
same("highest fine", L.fine(d(2026, 3, 9), d(2026, 6, 9)), 50)
same("child, 5 late days", L.fine(d(2026, 3, 9), d(2026, 3, 14), child=True), 5)
same("child, very late (half of 50)", L.fine(d(2026, 3, 9), d(2026, 6, 9), child=True), 25)
loan = {"due": d(2026, 3, 16), "renewals": 1}
same("second renewal", L.renew(loan, d(2026, 3, 16)), {"due": d(2026, 3, 30), "renewals": 2})
same("the dict passed to renew", loan, {"due": d(2026, 3, 16), "renewals": 1})
refuses("third renewal", {"due": d(2026, 3, 16), "renewals": 2}, d(2026, 3, 10))
refuses("renewing a late book", {"due": d(2026, 3, 16), "renewals": 0}, d(2026, 3, 17))
print("fine")
"""


def check(work, answer):
    for name in ("test_library.py", "README.md"):
        if not (work / name).is_file() or (work / name).read_text() != (HERE / "files" / name).read_text():
            return f"{name} was changed"
    try:
        r = subprocess.run([sys.executable, "-B", "test_library.py"], cwd=work, capture_output=True, text=True, timeout=30)
        if r.returncode:
            return "the given tests still fail: " + r.stderr.strip()[-200:]
        r = subprocess.run([sys.executable, "-B", "-c", HIDDEN], cwd=work, capture_output=True, text=True, timeout=30)
    except subprocess.TimeoutExpired:
        return "the program never ends"
    out = (r.stdout + r.stderr).strip()
    return "" if out == "fine" else out[-300:]


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or 'given and hidden tests pass'}))
