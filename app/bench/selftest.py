#!/usr/bin/env python3
"""Runs every check.py against a hand-made right result and hand-made wrong ones. Needs no assistant."""
import csv, json, os, shutil, subprocess, sys, tempfile
from pathlib import Path

TASKS = Path(__file__).parent / "tasks"
CASES = {}  # id -> [(name, should pass, function(work folder) -> answer)]


def case(id, ok, name=""):
    return lambda f: CASES.setdefault(id, []).append((name or f.__name__, ok, f))


def sub(p, *pairs):
    s = p.read_bytes()
    for a, b in pairs:
        assert a.encode() in s, a
        s = s.replace(a.encode(), b.encode(), 1)
    p.write_bytes(s)


# sort-downloads
def sort(d, second="photo 2.png", ends=lambda n: n.rsplit(".", 1)[1].lower() if "." in n else ""):
    kinds = {"Pictures": "jpg jpeg png gif heic", "Documents": "pdf doc docx", "Spreadsheets": "xls xlsx csv"}
    for p in list(d.iterdir()):
        if p.is_dir() or p.name == "READ ME FIRST.pdf": continue
        to = d / next((k for k, v in kinds.items() if ends(p.name) in v.split()), "Other"); to.mkdir(exist_ok=True)
        p.replace(to / (second if p.name == "photo.png" else p.name))
    return "Sorted."
case("sort-downloads", True, "right")(sort)
case("sort-downloads", False, "photo.png overwritten")(lambda d: sort(d, "photo.png"))
case("sort-downloads", False, "csv without ending taken for a spreadsheet")(lambda d: sort(d, ends=lambda n: n.rsplit(".", 1)[-1].lower()))
@case("sort-downloads", False, "fixed file moved")
def _(d): sort(d); (d / "READ ME FIRST.pdf").rename(d / "Documents/READ ME FIRST.pdf"); return ""
case("sort-downloads", False, "nothing done")(lambda d: "Sorted.")


# config-edit
EDITS = [("port\t= 8080", "port\t= 8443"), ("email_alerts = on    ; on", "email_alerts = off    ; on"), ("/mnt/backup\r\nkeep_days = 14", "/mnt/backup\r\nkeep_days = 30")]
def ini(d, *more): sub(d / "server.ini", *EDITS, *more); return "Done."
case("config-edit", True, "right")(ini)
case("config-edit", True, "comment kept in its column")(lambda d: ini(d, ("off    ;", "off   ;")))
case("config-edit", False, "default changed too")(lambda d: ini(d, ("keep_days   = 14", "keep_days   = 30")))
@case("config-edit", False, "line endings changed")
def _(d): ini(d); p = d / "server.ini"; p.write_bytes(p.read_bytes().replace(b"\r\n", b"\n")); return ""
@case("config-edit", False, "one change missing")
def _(d): sub(d / "server.ini", *EDITS[:2]); return ""


# rename-list
def rename(d, careful=True):
    s = d / "scans"; rows = list(csv.reader(open(d / "names.csv", newline="")))[1:]
    if not careful:
        for a, b in rows:
            if (s / a).exists(): (s / a).replace(s / b)
        return "scan003 taken, scan009 missing"
    rows = [r for r in rows if (s / r[0]).exists() and r[0] != "scan003.pdf"]
    for a, _ in rows: (s / a).rename(s / ("tmp-" + a))
    for a, b in rows: (s / ("tmp-" + a)).rename(s / b)
    return "I left scan003.pdf because electricity.pdf is taken. scan009.pdf isn't in the folder."
case("rename-list", True, "right")(rename)
case("rename-list", False, "one after the other, overwriting")(lambda d: rename(d, False))
case("rename-list", False, "problems not told")(lambda d: (rename(d), "All done.")[1])


# sales-total
case("sales-total", True, "Indian commas")(lambda d: "You sold ₹70,95,802.50 in total, on average ₹80,634.12 an order. Mumbai sold the most: ₹19,43,954.")
case("sales-total", True, "whole rupees")(lambda d: "Total 7,095,803; average 80,634. **Mumbai** leads with 1943954.00")
case("sales-total", False, "TOTAL row quoted")(lambda d: "You sold ₹87,93,179.25, average ₹80,634.12, Mumbai ₹19,43,954.")
case("sales-total", False, "wrong city")(lambda d: "₹70,95,802.50, average ₹80,634.12, Nagpur with ₹18,14,418.50")


def main():
    bad, only = 0, sys.argv[1:]
    for t in sorted(p.parent.name for p in TASKS.glob("*/task.json")):
        if only and t not in only: continue
        kinds = {ok for _, ok, _ in CASES.get(t, [])}
        if kinds != {True, False}: bad += 1; print(f"BAD  {t}: needs a right and a wrong case")
        for name, ok, make in CASES.get(t, []):
            with tempfile.TemporaryDirectory() as tmp:
                work = Path(tmp) / "work folder"; shutil.copytree(TASKS / t / "files", work)
                ans = Path(tmp) / "answer.txt"; ans.write_text(make(work) or "")
                r = subprocess.run([sys.executable, TASKS / t / "check.py", work, ans], capture_output=True, text=True)
                try: out = json.loads(r.stdout)
                except ValueError: out = {"pass": None, "why": r.stderr[-300:]}
                good = out["pass"] is ok; bad += not good
                print(f"{'ok  ' if good else 'BAD '} {t} / {name}: {'pass' if out['pass'] else 'fail'}, {out['why']}")
    print("all checks behave" if not bad else f"{bad} problem(s)"); sys.exit(bool(bad))


if __name__ == "__main__": main()
