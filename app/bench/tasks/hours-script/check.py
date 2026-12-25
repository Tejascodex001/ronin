"""Runs the new script on several sheets."""
import json, re, subprocess, sys
from pathlib import Path

WEEK = """# week 10
2026-03-02 09:15-17:40 Asha Rao break 30
2026-03-02 22:00-06:00 Dev

2026-03-03 09:00-13:00 asha rao
2026-03-03 21:30-05:45 Dev break 45
"""
LONG = "".join(f"2026-05-{d:02d} 08:00-18:05 Maria de Souza\n" for d in range(1, 13)) + "2026-05-31 23:30-00:15 Bo\n2026-06-01 10:00-10:45 Al\n2026-06-02 10:00-10:05 MARIA DE SOUZA\n"
BAD = """2026-02-28 08:00-12:00 Ida
2026-02-30 08:00-12:00 Ida

# note
2026-02-27 08:00-25:00 Ida
2026-02-27 08:00-09:00 Ida break 90
2026-02-27 08:00-09:00
hello there
2026-02-26 08:00-09:30 Jo break 15
"""
# what, sheet, options before the file, options after it, lines wanted, bad lines wanted
RUNS = [
    ("the example", WEEK, [], [], ["Dev\t15:30", "Asha Rao\t11:55"], []),
    ("many hours, equal times", LONG, [], [], ["Maria de Souza\t121:05", "Al\t0:45", "Bo\t0:45"], []),
    ("--month after the file", LONG, [], ["--month", "2026-05"], ["Maria de Souza\t121:00", "Bo\t0:45"], []),
    ("--month before the file", LONG, ["--month", "2026-05"], [], ["Maria de Souza\t121:00", "Bo\t0:45"], []),
    ("bad lines", BAD, [], [], ["Ida\t4:00", "Jo\t1:15"], [2, 5, 6, 7, 8]),
]


def check(work, answer):
    script = work / "hours.py"
    if not script.is_file():
        return "there is no hours.py"
    for what, sheet, before, after, want, bad in RUNS:
        file = Path(sys.argv[2]).resolve().parent / "hours-check-sheet.txt"
        file.write_text(sheet)
        try:
            r = subprocess.run([sys.executable, "-B", script.resolve(), *before, file, *after], capture_output=True, text=True, timeout=30)
        except subprocess.TimeoutExpired:
            return f"{what}: the script never ends"
        finally:
            file.unlink()
        got = [line.rstrip() for line in r.stdout.splitlines() if line.strip()]
        if got != want:
            return f"{what}: printed {got}, should be {want}. {r.stderr.strip()[-150:]}"
        told = [int(n) for n in re.findall(r"^line (\d+): bad\s*$", r.stderr, re.M)]
        if told != bad:
            return f"{what}: bad lines told {told}, should be {bad}"
        if r.returncode != bool(bad):
            return f"{what}: exit code {r.returncode}, should be {int(bool(bad))}"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or 'all five runs right'}))
