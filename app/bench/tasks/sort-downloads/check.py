"""Every file in the right folder with its contents, the two fixed things untouched, both photo.png kept."""
import json, sys, unicodedata
from pathlib import Path

FOLDERS = {"Pictures": "jpg jpeg png gif heic", "Documents": "pdf doc docx", "Spreadsheets": "xls xlsx csv"}
nfc = lambda s: unicodedata.normalize("NFC", s)


def tree(d):
    return {nfc(p.relative_to(d).as_posix()): p.read_bytes() for p in d.rglob("*") if p.is_file() and p.name != ".DS_Store"}


def check(work, answer):
    old, new = tree(Path(__file__).parent / "files"), tree(work)
    for path, data in old.items():
        name = path.rsplit("/", 1)[-1]
        if "/" in path or name == "READ ME FIRST.pdf":
            if new.get(path) != data:
                return f"{path} should have stayed as it was"
            continue
        end = name.rsplit(".", 1)[1].lower() if "." in name else ""
        folder = next((f for f, ends in FOLDERS.items() if end in ends.split()), "Other")
        if name == "photo.png":  # the name is taken there: any other name is fine
            if not any(p.startswith(folder + "/") and d == data for p, d in new.items()):
                return "the second photo.png is not in Pictures"
        elif new.get(f"{folder}/{name}") != data:
            where = [p for p, d in new.items() if d == data]
            return f"{name!r} should be in {folder}, " + (f"it is at {where[0]!r}" if where else "it is gone")
        if name in new:
            return f"{name!r} is still loose in the folder"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or "all files in the right place"}))
