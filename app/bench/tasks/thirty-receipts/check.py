"""30 right rows in the right order, and the sum in the answer."""
import csv, json, re, sys
from pathlib import Path

WANT = """\
r245.txt,2026-01-15,Quick Print,2289.00
r159.txt,2026-01-20,Hotel Annapurna,3062.50
r933.txt,2026-01-27,Cafe Monsoon,1041.00
r164.txt,2026-02-17,Metro Medicals,2145.50
r312.txt,2026-02-19,Blue Tailors,2341.35
r364.txt,2026-03-10,Hotel Annapurna,3176.50
r495.txt,2026-03-16,Daily Dairy,746.00
r199.txt,2026-04-13,Quick Print,440.00
r486.txt,2026-04-22,Green Basket,1273.00
r843.txt,2026-05-01,Green Basket,3498.50
r927.txt,2026-05-04,Hotel Annapurna,1208.50
r735.txt,2026-05-11,City Fuels,1963.00
r721.txt,2026-05-21,Cafe Monsoon,1846.00
r216.txt,2026-07-13,Blue Tailors,2213.10
r778.txt,2026-07-16,Shree Hardware,1701.52
r600.txt,2026-07-18,Book Corner,3901.50
r188.txt,2026-07-23,Daily Dairy,3013.00
r210.txt,2026-07-29,Blue Tailors,2271.15
r629.txt,2026-07-30,Green Basket,3765.50
r652.txt,2026-08-01,Daily Dairy,5122.00
r807.txt,2026-08-25,Metro Medicals,3860.50
r446.txt,2026-08-28,Quick Print,4801.00
r138.txt,2026-09-04,City Fuels,3047.50
r695.txt,2026-09-10,Shree Hardware,492.45
r340.txt,2026-09-11,Cafe Monsoon,1926.00
r609.txt,2026-09-15,City Fuels,1026.50
r949.txt,2026-09-21,Book Corner,868.50
r165.txt,2026-09-28,Metro Medicals,5929.50
r765.txt,2026-10-25,Book Corner,2644.00
r776.txt,2026-11-29,Shree Hardware,2855.48"""


def table(path):
    with open(path, newline="", encoding="utf-8-sig") as f:
        return [[cell.strip() for cell in row] for row in csv.reader(f) if any(cell.strip() for cell in row)]


def plain(s):
    return re.sub(r"[^a-z]", "", s.lower())


def check(work, answer):
    if not (work / "receipts.csv").is_file():
        return "there is no receipts.csv"
    head, *rows = table(work / "receipts.csv") or [[]]
    if [h.lower() for h in head] != ["file", "date", "shop", "total"]:
        return f"the columns are {head}"
    want = {line.split(",")[0]: line.split(",") for line in WANT.splitlines()}
    for row in rows:
        name = Path(row[0]).name
        right = want.get(name if name.endswith(".txt") else name + ".txt")
        if not right or len(row) != 4:
            return f"unexpected row {row}"
        if row[1] != right[1] or row[3] != right[3] or plain(row[2]) != plain(right[2]):
            return f"{row} should be {right}"
    if len(rows) != 30:
        return f"{len(rows)} rows instead of 30"
    if [r[1] for r in rows] != sorted(r[1] for r in rows):
        return "the rows are not sorted by date"
    if len({Path(r[0]).stem for r in rows}) != 30:
        return "a receipt is there twice"
    if not any(abs(float(n.replace(",", "")) - 74470.05) < 0.01 for n in re.findall(r"\d[\d,]*(?:\.\d+)?", answer)):
        return "the sum 74470.05 is not in the answer"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or '30 rows and the sum right'}))
