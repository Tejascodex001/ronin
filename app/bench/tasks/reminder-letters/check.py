"""The right seven letters, word for word."""
import json, re, sys
from pathlib import Path

HERE = Path(__file__).parent
# number: first name, full name, open amount, due date, late before
WANT = {
    "102": ("Bimal", "Bimal Sen", "1,250.00", "5 January 2027", True),
    "104": ("Devika Rani", "Devika Rani Nair", "6,000.00", "15 January 2027", False),
    "105": ("Eknath", "Eknath Shinde", "899.50", "1 February 2027", False),
    "106": ("Fatima", "Fatima Ansari", "6,000.00", "31 January 2027", True),
    "107": ("Gita", "Gita Rao", "0.75", "5 January 2027", False),
    "110": ("Isha", "Isha Van der Berg", "10,000.00", "10 February 2027", True),
    "111": ("Joseph, Jr.", "Joseph, Jr. Thomas", "1,000.00", "5 January 2027", False),
}


def lines(text):  # blank lines and spaces at the end of a line do not matter
    return [line.rstrip() for line in text.splitlines() if line.strip()]


def check(work, answer):
    have = {p.name for p in (work / "letters").glob("*") if p.name != ".DS_Store"}
    if have != {n + ".txt" for n in WANT}:
        return f"letters has {sorted(have)}, it should be the members {', '.join(WANT)}"
    template = (HERE / "files/template.txt").read_text()
    for number, (first, full, amount, due, late) in WANT.items():
        text = re.sub(r"\[IF LATE BEFORE\]\n(.*?)\[END\]\n", r"\1" if late else "", template, flags=re.S)
        for key, value in {"full name": full, "number": number, "first name": first, "amount": amount, "year": "2026", "due date": due}.items():
            text = text.replace("{{" + key + "}}", value)
        got, want = lines((work / "letters" / f"{number}.txt").read_text(encoding="utf-8-sig")), lines(text)
        if got != want:
            a, b = next(((a, b) for a, b in zip(got, want) if a != b), (f"{len(got)} lines", f"{len(want)} lines"))
            return f"{number}.txt: {a!r} should be {b!r}"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or 'seven right letters'}))
