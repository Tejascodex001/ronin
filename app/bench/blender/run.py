#!/usr/bin/env python3
"""Real jobs in Blender, and what is truly there afterwards. Ronin gets plain sentences; the checks ask Blender, never Ronin, and a picture of the result is kept for a person to look at.
app/bench/blender/run.py app/build-x <folder for pictures and logs> [names] [--window]   Without --window Blender runs hidden. With it, it is the real app in front of you, opened by Ronin himself."""
import json, os, pathlib, re, shutil, socket, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
here = pathlib.Path(__file__).resolve().parents[2]; exe = pathlib.Path(sys.argv[1]).resolve() / "Ronin.app/Contents/MacOS/Ronin"; out = pathlib.Path(sys.argv[2]).resolve(); out.mkdir(parents=True, exist_ok=True); only = [x for x in sys.argv[3:] if x[:2] != "--"]; window = "--window" in sys.argv
url, model = (here / "brain.local").read_text().split()[:2]
def ask(p, **q):
    s = socket.socket(socket.AF_UNIX); s.settimeout(240); s.connect(p); s.sendall(json.dumps(q).encode() + b"\n"); d = b""
    while not d.endswith(b"\n"):
        x = s.recv(65536)
        if not x: break
        d += x
    return json.loads(d)
def objs(s, kind="mesh"): return {n: o for n, o in s["objects"].items() if o["type"] == kind}
def high(s): return max((float(o["z"].split(" to ")[1]) for o in objs(s).values() if "z" in o), default=0) - min((float(o["z"].split(" to ")[0]) for o in objs(s).values() if "z" in o), default=0)
def paints(s): return " ".join(" ".join(o.get("materials", [])) for o in s["objects"].values())
D = str(pathlib.Path.home() / ("Documents/Ronin Test/blender" + "-window" * window))
# What is said, and what has to be true in Blender after each sentence.
J = {
 "monkey": [("open blender, add a monkey head to the scene", {"a monkey head is there (507 points)": lambda s, w: any(o["points"] >= 500 for o in objs(s).values())}),
            ("okay now give it smooth shading", {"every face is smooth": lambda s, w: any(o["points"] >= 500 and o["smooth"] == "yes" for o in objs(s).values())}),
            ("look at it from the top", {**({"seen from the top": lambda s, w: s.get("seen from") == "top"} if window else {})}),
            ("make it red and shiny", {"red": lambda s, w: any(red(m) for o in objs(s).values() for m in o.get("materials", []))}),
            (f"save it as {D}/monkey.blend", {"the file is there": lambda s, w: os.path.getsize(D + "/monkey.blend") > 50000})],
 "house": [("in blender build me a small house with a pitched roof, a door, two windows and a chimney", {"it holds together": lambda s, w: whole(w), "at least six parts": lambda s, w: len(objs(s)) >= 6 or sum(o["faces"] for o in objs(s).values()) > 40, "the start cube is gone or is the house": lambda s, w: "Cube" not in s["objects"] or s["objects"]["Cube"]["size"] != [2, 2, 2]}),
           ("make the roof dark red and the walls cream", {"a red roof": lambda s, w: any("roof" in n.lower() and any(red(m) for m in o.get("materials", [])) for n, o in objs(s).items())}),
           ("the house is too short, make it one floor higher", {"it still holds together": lambda s, w: whole(w), "higher than before": lambda s, w: high(s) > w["high"] * 1.25}),
           (f"render a picture of it to {D}/house.png", {"a real picture": lambda s, w: picture(D + "/house.png")})],
 "donut": [("make a donut in blender with pink icing and sprinkles on a plate", {"it holds together": lambda s, w: whole(w), "a ring": lambda s, w: any(re.search("donut|dough|torus|ring", n, re.I) for n in objs(s)), "sprinkles": lambda s, w: sum("sprinkle" in n.lower() for n in s["objects"]) >= 8 or any("sprinkle" in n.lower() and o.get("faces", 0) > 60 for n, o in s["objects"].items()), "pink": lambda s, w: any(pink(m) for o in objs(s).values() for m in o.get("materials", []))}),
           ("add a camera and nice light, and render it to " + D + "/donut.png", {"camera and light": lambda s, w: s["camera"] and objs(s, "light"), "a real picture": lambda s, w: picture(D + "/donut.png")})],
 "bounce": [("in blender animate a ball that bounces three times and then lies still, and put a floor under it", {"the ball moves": lambda s, w: any("moves" in o for o in s["objects"].values()), "it bounces three times": lambda s, w: w["bounces"] == 3}),
            (f"make a film of it, {D}/bounce.mp4, small and quick", {"a film that plays": lambda s, w: film(D + "/bounce.mp4")})],
 "chair": [("model a simple wooden chair in blender, with four legs, a seat and a back rest", {"it holds together": lambda s, w: whole(w), "four legs": lambda s, w: sum("leg" in n.lower() for n in objs(s)) == 4 or len(objs(s)) == 1, "a person could sit on it": lambda s, w: .3 < high(s) < 2.5}),
           ("now make six of them around a round table", {"six chairs": lambda s, w: w["groups"] >= 6, "a table": lambda s, w: any("table" in n.lower() for n in s["objects"])}),
           ("take one chair away", {"five chairs": lambda s, w: w["count"] < w["was"]})],
}
def shown(): return [l for l in subprocess.run(["ps", "-axo", "command"], capture_output=True, text=True).stdout.splitlines() if "Blender.app/Contents/MacOS/Blender" in l and "--background" not in l]
def whole(w): return not [x for x in w["odd"] if re.search("groups that|In the air|no longer|Hidden", x)]
def rgb(m): g = re.search(r"rgb ([\d.]+) ([\d.]+) ([\d.]+)", m); return tuple(map(float, g.groups())) if g else (0, 0, 0)
def red(m): r, g, b = rgb(m); return r > .1 and r > 2 * g and r > 2 * b
def pink(m): r, g, b = rgb(m); return r > .5 and r > g * 1.3 and b > g * .9
def picture(p):
    r = subprocess.run(["ffmpeg", "-v", "error", "-i", p, "-vf", "scale=32:18,format=gray", "-f", "rawvideo", "-"], capture_output=True).stdout
    return len(r) == 576 and max(r) - min(r) > 40
def film(p): r = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", p], capture_output=True, text=True).stdout.strip(); return r and float(r) > 1
BOUNCES = "s=bpy.context.scene; n=s.frame_current; best=0\nfor o in s.objects:\n    if o.animation_data or o.parent and o.parent.animation_data:\n        z=[]\n        for f in range(s.frame_start,s.frame_end+1):\n            s.frame_set(f); z.append(round(o.matrix_world.translation.z,3))\n        top=max(z)-min(z)\n        ups=0; low=True\n        k=[z[0]]+[q for p,q in zip(z,z[1:]) if q!=p]\n        ups=sum(1 for a,b,c in zip(k,k[1:],k[2:]) if b>a and b>c and b-min(z)>0.02*top)\n        best=max(best,ups)\ns.frame_set(n); print(best)"
def one(name):
    t = tempfile.mkdtemp(prefix="rb.", dir="/tmp"); line = t + "/b" if not window else str(pathlib.Path.home() / "Library/Application Support/Ronin/blender.sock"); env = dict(os.environ, RONIN_TRAIL="1"); p = None; os.makedirs(D, exist_ok=True)
    if not window:
        env["RONIN_BLENDER"] = line; p = subprocess.Popen(["blender", "--background", "--factory-startup", "--python", str(here / "blender/bridge.py"), "--", "--ronin", line], stdout=open(out / f"{name}-blender.txt", "w"), stderr=subprocess.STDOUT)
        for _ in range(200):
            if os.path.exists(line): break
            time.sleep(.1)
    log = out / f"{name}.txt"; say = "|".join(x for s, _ in J[name] for x in (s, "end", "7")); began = time.time(); bad = []; lines = []
    q = subprocess.Popen([exe, "--quiet", "--yes", "--brain", url, "--model", model, "--talk", say], stdout=open(log, "w"), stderr=subprocess.STDOUT, env=env); w = {"high": 0, "count": 0, "was": 0}
    for i, (s, checks) in enumerate(J[name]):
        t0 = time.time()
        while q.poll() is None and len(re.findall(r"^[\d.]+s RONIN", log.read_text(errors="replace"), re.M)) <= i and time.time() - t0 < 420: time.sleep(.3)
        took = time.time() - t0
        if window: subprocess.run(["screencapture", "-x", "-t", "jpg", str(out / f"{name}-{i + 1}-screen.jpg")])
        if s.startswith("quit"): r = {}; time.sleep(3); lines.append(f"   {'WRONG Blender is still open' if shown() else 'ok    Blender is closed'}  [{took:.0f} s]"); shown() and bad.append("still open"); break
        try:
            r = ask(line, code=BOUNCES) if name == "bounce" else ask(line); sc = r["scene"]; w["odd"] = r.get("odd", []); w["bounces"] = int(r["printed"] or 0) if name == "bounce" else 0; names = [n for n in sc["objects"] if "chair" in n.lower()]
            w["count"] = len(sc["objects"]); w["groups"] = len({re.search(r"(\d+)", n)[1] if re.search(r"\d", n) else "0" for n in names})
        except Exception as x: sc = {"objects": {}}; bad.append(f"Blender does not answer after “{s[:40]}”: {x}"); lines.append(f"   WRONG no Blender after: {s}"); break
        for what, ok in checks.items():
            try: good = bool(ok(sc, w))
            except Exception as x: good = False; what += f" ({type(x).__name__}: {x})"
            lines.append(f"   {'ok   ' if good else 'WRONG'} {what}  [{s[:60]}, {took:.0f} s]"); good or bad.append(what); lines += [] if good or "hold" not in what else ["         " + x for x in w["odd"]]
        w["high"], w["was"] = high(sc), w["count"]
        try:
            v = ask(line, sheet=f"{t}/v")["sheet"]; subprocess.run(["ffmpeg", "-v", "error", "-y", *sum((["-i", f] for f in v), []), "-filter_complex", "[0][1]hstack[a];[2][3]hstack[b];[a][b]vstack", str(out / f"{name}-{i + 1}.png")])
        except Exception as x: lines.append(f"   no picture: {x}")
    try: q.wait(20)
    except subprocess.TimeoutExpired: q.kill()
    if p: open(line + ".end", "w").close(); p.wait(10)
    for f in pathlib.Path(D).glob("*"):   # what he made for the user, to be looked at
        if f.suffix == ".png": shutil.copy(f, out / f"{name}-made-{f.name}")
        if f.suffix == ".mp4": subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", str(f), "-vf", "fps=6,scale=320:-2,tile=6x4", "-frames:v", "1", str(out / f"{name}-made-{f.stem}.png")])
    return name, time.time() - began, bad, lines
if window:
    while "ScreenIsLocked\"=Yes" in subprocess.run(["ioreg", "-n", "Root", "-d1", "-w0"], capture_output=True, text=True).stdout: time.sleep(5)   # behind a lock screen nothing can be seen
    if shown(): sys.exit("A Blender is open already. It may be somebody's work; nothing was done.")
    for l in J.values(): l.append(("quit blender, don't save", {"Blender is closed": lambda s, w: not shown()}))
    while (n := int(re.search(r'"HIDIdleTime" = (\d+)', subprocess.run(["ioreg", "-c", "IOHIDSystem", "-d", "4"], capture_output=True, text=True).stdout)[1]) / 1e9) < 180: time.sleep(181 - n)
names = only or list(J); shutil.rmtree(D, ignore_errors=True)
with ThreadPoolExecutor(1 if window else 2) as e:
    all_ = 0
    for n, s, bad, lines in e.map(one, names): all_ += not bad; print(f"{'GOOD ' if not bad else 'WRONG'} {n}, {s:.0f} s", *lines, sep="\n", flush=True)
print(f"{all_} of {len(names)} jobs right, by what Blender says. Look at the pictures in {out} too.")
