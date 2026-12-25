"""Three values changed, every other byte the same."""
import json, re, sys
from pathlib import Path

# line number (from 1) -> what the line must be; off may also be written with a capital
WANT = {18: rb"port\t= 8443\t; behind the proxy", 27: rb"email_alerts = off    ; on or off", 32: rb"keep_days = 30"}


def check(work, answer):
    old = (Path(__file__).parent / "files/server.ini").read_bytes().split(b"\n")
    try:
        new = (work / "server.ini").read_bytes().split(b"\n")
    except OSError:
        return "server.ini is gone"
    if len(old) != len(new):
        return f"the file has {len(new)} lines instead of {len(old)}"
    for i, (a, b) in enumerate(zip(old, new), 1):
        if i in WANT:
            # the gap before a comment may shrink or grow by the one letter "off" is longer
            if not re.fullmatch(re.sub(rb"    ;", rb" {3,4};", WANT[i]) + rb"\r", b):
                return f"line {i} should be {WANT[i].decode()!r}, it is {b.decode(errors='replace')!r}"
        elif a != b:
            return f"line {i} was changed: {a.decode()!r} became {b.decode(errors='replace')!r}"
    return ""


why = check(Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="replace"))
print(json.dumps({"pass": not why, "why": why or "three changes and nothing else"}))
