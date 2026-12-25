"""Every link leads where it led before, and nothing but link targets changed."""
import json, re, sys
from pathlib import Path

HERE = Path(__file__).parent
LINK = re.compile(r"""(?<=\]\()<?([^)\s>]+)>?|(?<=\]: )<?([^\s>]+)>?|(?<=href=")([^"]+)|(?<=src=")([^"]+)""")
OLD, NEW = "guide.md", "setup/start.md"


def goal(page, link):
    """Where a link on a page leads, as a path inside the handbook."""
    if "://" in link:
        return link
    path, _, mark = link.partition("#")
    parts = page.split("/")[:-1]
    for step in path.split("/") if path else []:
        if step == ".." and parts:
            parts.pop()
        elif step not in ("", "."):
            parts.append(step)
    return ("/".join(parts) if path else page) + "#" + mark


def pages(d):
    return {p.relative_to(d).as_posix(): p.read_text() for p in d.rglob("*") if p.is_file() and p.name != ".DS_Store"}


def check(work, answer):
    old, new = pages(HERE / "files/handbook"), pages(work / "handbook")
    if OLD in new:
        return "guide.md is still in its old place"
    if set(new) != set(old) - {OLD} | {NEW}:
        return f"the pages are now {sorted(new)}"
    for page, text in old.items():
        now = NEW if page == OLD else page
        links, links2 = ([next(filter(None, m.groups())) for m in LINK.finditer(t)] for t in (text, new[now]))
        if LINK.sub("LINK", text) != LINK.sub("LINK", new[now]):
            return f"{now}: more than link targets changed"
        for a, b in zip(links, links2):
            want = goal(page, a)
            if want.split("#")[0] == OLD:
                want = NEW + "#" + want.partition("#")[2]
            if goal(now, b) != want:
                return f"{now}: the link {a!r} is now {b!r} and does not lead to {want.strip('#')}"
            if a != b and now != NEW and not want.startswith(NEW):
                return f"{now}: the link {a!r} did not need a change"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or 'the page moved and every link works'}))
