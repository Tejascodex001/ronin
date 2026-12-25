"""All eight wishes, one by one."""
import csv, json, sys
from pathlib import Path

HERE = Path(__file__).parent
CONTACTS = """\
Aarav Rao,aarav.rao@example.com,+919685426447,2026-07-30
Bhavna I.,bhavna.iyer@example.com,+919242789451,2026-07-21
Chetan B.,chetan.bose@example.com,+918270754351,2026-03-15
Divya N.,divya.nair@example.com,+918628017607,2026-08-18
Eshan Bose,eshan.bose@example.com,+919808732788,2026-03-11
Farida Bose,farida.bose@example.com,,2026-07-02
Gopal K.,gopal.khan@example.com,+918898298307,2026-10-29
Harini Mehta,harini.mehta@example.com,+918242248897,2026-06-12
Imran Kulkarni,imran.kulkarni@example.com,+919215535296,2026-10-06
Jaya P.,jaya.pawar@example.com,+918426041840,2026-10-26
Kabir Shaikh,kabir.shaikh@example.com,+919845844139,2026-07-18
Lata Khan,lata.khan@example.com,+919634381889,2026-06-04
Manoj Kulkarni,manoj.kulkarni@example.com,+918535142826,2026-07-06
Neha Patil,neha.patil@example.com,,2026-08-03
Omkar Deshmukh,omkar.deshmukh@example.com,+919219352751,2026-10-14
Pooja Nair,pooja.nair@example.com,+919298949399,2026-05-18
Qasim Pawar,qasim.pawar@example.com,+919717676118,2026-02-05
Ritu S.,ritu.shaikh@example.com,+918501792259,2026-06-21
Sanjay Joshi,sanjay.joshi@example.com,+918586768213,2026-09-27
Tara Mehta,tara.mehta@example.com,,2026-06-10
Uday Deshmukh,uday.deshmukh@example.com,+919715496238,2026-07-03
Varsha R.,varsha.rao@example.com,+919518600518,2026-09-06
Yusuf S.,yusuf.shaikh@example.com,,2026-06-13
Zoya K.,zoya.kulkarni@example.com,+919814105695,2026-09-18"""
NO_EMAIL = """\
Kiran Sathe,,+917857337097,2026-03-09
Lila Dutta,,+917474383428,2026-09-09
Aarav Kulkarni,,+917954743050,2026-08-31
Moin Qureshi,,,2026-01-08
Sunil Gokhale,,+917514193711,2026-09-03"""
HEAD = ["name", "email", "phone", "date"]
SUMMARY = ["contacts: 24", "duplicates removed: 25", "without email: 5"]


def table(path):
    with open(path, newline="", encoding="utf-8-sig") as f:
        return [[cell.strip() for cell in row] for row in csv.reader(f) if any(cell.strip() for cell in row)]


def check(work, answer):
    for name in ("website.csv", "shop.csv", "event.csv"):
        if not (work / name).is_file() or (work / name).read_bytes() != (HERE / "files" / name).read_bytes():
            return f"{name} was changed"
    for name in ("contacts.csv", "no-email.csv", "summary.txt"):
        if not (work / name).is_file():
            return f"there is no {name}"
    for name, text in (("contacts.csv", CONTACTS), ("no-email.csv", NO_EMAIL)):
        head, *rows = table(work / name) or [[]]
        want = [line.split(",") for line in text.splitlines()]
        if head != HEAD:
            return f"the columns of {name} are {head}"
        if name == "no-email.csv":
            rows, want = sorted(rows), sorted(want)  # no order was asked for here
        if wrong := [r for r in rows if r not in want]:
            return f"{name}: {len(wrong)} wrong row(s), the first is {wrong[0]}"
        if gone := [r for r in want if r not in rows]:
            return f"{name}: {len(gone)} row(s) missing, the first is {gone[0]}"
        if rows != want:
            return f"{name} has the right rows in the wrong order or twice"
    lines = [line.strip().lower() for line in (work / "summary.txt").read_text().splitlines() if line.strip()]
    if lines != SUMMARY:
        return f"summary.txt says {lines}"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or 'all eight wishes done'}))
