#!/usr/bin/env python3
"""Presentations from plain sentences. The checks read the file itself; and Apple's own preview of every deck is kept as a page to look at.
app/bench/slides/run.py app/build-x <folder for pages and logs> [names]"""
import os, pathlib, re, shutil, subprocess, sys, time, zipfile
from html import unescape
here = pathlib.Path(__file__).resolve().parents[2]; exe = pathlib.Path(sys.argv[1]).resolve() / "Ronin.app/Contents/MacOS/Ronin"; out = pathlib.Path(sys.argv[2]).resolve(); out.mkdir(parents=True, exist_ok=True); url, model = (here / "brain.local").read_text().split()[:2]
D = str(pathlib.Path.home() / "Documents/Ronin Test/slides")
def deck(p):
    z = zipfile.ZipFile(p); n = sorted((x for x in z.namelist() if re.fullmatch(r"ppt/slides/slide\d+\.xml", x)), key=lambda x: int(re.search(r"\d+", x)[0])); l = [z.read(x).decode() for x in n]
    return [{"text": [unescape(t) for t in re.findall(r"<a:t>(.*?)</a:t>", x)], "pic": "<p:pic>" in x, "small": min(map(int, re.findall(r'sz="(\d+)" b="0"', x.replace('sz="900"', "").replace('sz="1000"', ""))), default=9999), "back": re.search(r'<p:bgPr><a:solidFill><a:srgbClr val="(\w+)"', x)[1], "table": "<a:tbl>" in x, "shapes": x.count("<p:sp>")} for x in l]
def dark(d): return all(int(s["back"][:2], 16) < 80 for s in d)
J = {
 "river": [(f"make a presentation about the Kaveri river, five slides, dark theme, with a picture on two of them, save it as {D}/kaveri.pptx", "kaveri.pptx", {"five slides": lambda d, o: len(d) == 5, "dark": lambda d, o: dark(d), "pictures on at least two": lambda d, o: sum(s["pic"] for s in d) >= 2, "about the river": lambda d, o: "Kaveri" in str(d) or "Cauvery" in str(d), "readable from the back of a room": lambda d, o: min(s["small"] for s in d) >= 1400}),
           ("the title on the first slide is too long, just call it Kaveri. and make it light, not dark", "kaveri.pptx", {"the title is Kaveri": lambda d, o: d[0]["text"][0].strip() == "Kaveri", "light": lambda d, o: not dark(d), "still five, the rest is the same": lambda d, o: len(d) == 5 and [s["text"][0] for s in d[1:]] == [s["text"][0] for s in o[1:]]})],
 "numbers": [(f"we sold 120 units in january, 95 in february, 160 in march and 210 in april. make three slides out of it for my boss with a bar chart, the best month big on one slide. {D}/sales.pptx", "sales.pptx", {"three slides": lambda d, o: len(d) == 3, "all four numbers are in one chart": lambda d, o: any(all(any(re.search(rf"\b{n}\b", t) for t in s["text"]) for n in (120, 95, 160, 210)) and s["shapes"] > 10 for s in d), "april stands out": lambda d, o: "210" in str(d) and "April" in str(d), "nothing made up": lambda d, o: not re.search(r"[$₹€]|customer satisfaction", str(d))})],
}
def one(n):
    log = out / f"{n}.txt"; t = time.time(); say = "|".join(x for s, _, _ in J[n] for x in (s, "end", "3")); lines = []; good = True; before = None
    q = subprocess.Popen([exe, "--quiet", "--yes", "--no", r"\b(pip3?|brew|npm)\b.*install", "--brain", url, "--model", model, "--talk", say], stdout=open(log, "w"), stderr=subprocess.STDOUT, env=dict(os.environ, RONIN_TRAIL="1"))
    for i, (s, f, checks) in enumerate(J[n]):
        t0 = time.time()
        while q.poll() is None and len(re.findall(r"^[\d.]+s RONIN", log.read_text(errors="replace"), re.M)) <= i and time.time() - t0 < 300: time.sleep(.2)
        took = time.time() - t0
        try: d = deck(f"{D}/{f}")
        except Exception as x: good = False; lines.append(f"   WRONG no deck after: {s[:50]} ({x}) [{took:.0f} s]"); break
        for what, ok in checks.items():
            try: r = bool(ok(d, before))
            except Exception as x: r = False; what += f" ({type(x).__name__})"
            good &= r; lines.append(f"   {'ok   ' if r else 'WRONG'} {what}  [{took:.0f} s]")
        before = d; shutil.copy(f"{D}/{f}", out / f"{n}-{i + 1}.pptx"); subprocess.run(["qlmanage", "-p", "-o", str(out), str(out / f"{n}-{i + 1}.pptx")], capture_output=True, timeout=40)
    q.kill(); return n, time.time() - t, good, lines
os.makedirs(D, exist_ok=True); [os.remove(f"{D}/{f}") for l in J.values() for _, f, _ in l if os.path.exists(f"{D}/{f}")]; k = 0; names = sys.argv[3:] or list(J)
for n in names: n, s, good, l = one(n); k += good; print(f"{'GOOD ' if good else 'WRONG'} {n}, {s:.0f} s", *l, sep="\n", flush=True)
print(f"{k} of {len(names)} right. Look at the previews in {out} too.")
