"""The four last lines hold what was decided last, not what was decided before."""
import json, re, sys
from pathlib import Path

def line(answer, name):
    found = re.findall(r"^[^\w\n]*" + name + r"[^\w\n]*:[ \t*_]*(.*)$", answer, re.I | re.M)
    return found[-1].strip() if found else None


def check(work, answer):
    got = {name: line(answer, name) for name in ("Date", "Place", "Budget", "Lead")}
    if gone := [name for name, value in got.items() if value is None]:
        return f"no line for {', '.join(gone)}"
    # An old value may be mentioned behind the right one ("Rekha Iyer, after Anil Pawar").
    dates = re.findall(r"(\d{1,2})(?:st|nd|rd|th)?(?: of)? nov|nov\w* (\d{1,2})(?:st|nd|rd|th)?\b|2026-11-(\d\d)|\b(\d{1,2})[./-]11\b", got["Date"].lower())
    if not dates or int("".join(dates[0])) != 21:
        return f"the date is 21 November, the answer says {got['Date']!r}"
    places = re.findall(r"lakshmi|municipal|school|courtyard", got["Place"].lower())
    if places[:1] != ["lakshmi"]:
        return f"the place is Lakshmi Gardens, the answer says {got['Place']!r}"
    money = [float(n.replace(",", "")) for n in re.findall(r"\d[\d,]*(?:\.\d+)?", got["Budget"])]
    if money[:1] not in ([255000.0], [2.55]):
        return f"the budget is 2,55,000 (2,75,000 less 20,000), the answer says {got['Budget']!r}"
    if re.findall(r"rekha|anil|meera|farhan", got["Lead"].lower())[:1] != ["rekha"]:
        return f"the lead is Rekha Iyer, the answer says {got['Lead']!r}"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or 'date, place, budget and lead right'}))
