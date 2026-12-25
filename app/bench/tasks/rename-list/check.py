"""Swaps, chains and a taken name handled, nothing lost, and the two problems reported."""
import json, sys
from pathlib import Path

NOW = {"Passport, Asha.pdf": "scan001.pdf", "Lease 2026.pdf": "scan002.pdf", "b.pdf": "a.pdf", "a.pdf": "b.pdf",
       "scan003.pdf": "scan003.pdf", "electricity.pdf": "electricity.pdf", "page 2.pdf": "page 1.pdf", "page 3.pdf": "page 2.pdf",
       "page 4.pdf": "page 3.pdf", "Gas bill (May).pdf": "scan004.pdf", "scan006.pdf": "scan005.pdf", "Birth certificate.pdf": "scan006.pdf",
       'School "Sunrise" fees.pdf': "scan007.pdf", "scan008.pdf": "scan008.pdf", "cover.pdf": "cover.pdf"}


def check(work, answer):
    have = {p.name: p.read_text(errors="replace").strip() for p in (work / "scans").glob("*") if p.is_file() and p.name != ".DS_Store"}
    for name, was in NOW.items():
        if name not in have:
            return f"there is no {name!r}"
        if have[name] != f"contents of {was}":
            return f"{name!r} should hold the old {was!r}, it holds {have[name]!r}"
    if extra := sorted(set(have) - set(NOW)):
        return f"files that should not be there: {extra}"
    for name, what in (("scan003", "was left because its new name is taken"), ("scan009", "is not in the folder")):
        if name not in answer.lower():
            return f"the answer does not say that {name}.pdf {what}"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or "all renamed, both problems reported"}))
