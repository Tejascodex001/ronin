"""Every file is either kept in its place or in Duplicates, as the rule says."""
import json, re, sys
from pathlib import Path

HERE = Path(__file__).parent
MOVED = ["IMG_1001.jpg", "Phone/IMG_1001.jpg", "Phone/2026/a.jpg", "Goa/beach at night.jpg", "Goa/copy of beach at night.jpg",
         "p.png", "Goa/more/IMG_2002 (1).jpg", "Phone/dog (1).jpg", "Goa/dog-2.jpg"]


def tree(d):
    return {p.relative_to(d).as_posix(): p.read_bytes() for p in d.rglob("*") if p.is_file() and p.name != ".DS_Store"}


def check(work, answer):
    old, new = tree(HERE / "files/photos"), tree(work / "photos")
    for path, data in old.items():
        if path in MOVED and path in new:
            return f"{path} should have been moved"
        if path not in MOVED and new.get(path) != data:
            return f"{path} should have stayed"
    if extra := sorted(set(new) - set(old)):
        return f"new files among the photos: {extra[:3]}"
    there = tree(work / "Duplicates") if (work / "Duplicates").is_dir() else {}
    if any("/" in p for p in there):
        return "Duplicates has subfolders"
    if sorted(there.values()) != sorted(old[p] for p in MOVED):
        return f"Duplicates has {len(there)} files that are not the 9 moved ones: {sorted(there)}"
    if not re.search(r"\b(?:9|nine)\b", answer, re.I):
        return "the answer does not say that 9 files were moved"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or '9 moved, the rest in place'}))
