"""The whole way in the real app: Ronin looks at a window that names nothing, finds the thing, moves his pointer there and clicks, and the app itself says where it was hit.
   python3 live.py <build with test modes> <folder of make.py> <window> [--every n]. Works behind your windows, with your pointer left alone.
   With --say "…" (add --talk for the way a spoken sentence goes) his brain gets that sentence instead, and you see what he did."""
import json, os, pathlib, plistlib, re, shutil, subprocess, sys, tempfile, time
def idle(): return int(re.search(r'"HIDIdleTime" = (\d+)', subprocess.run(["ioreg", "-c", "IOHIDSystem"], capture_output=True, text=True).stdout)[1]) / 1e9
if "--away" in sys.argv:   # only while nobody is at the Mac
    until = time.time() + 1500
    while idle() < 40:
        if time.time() > until: sys.exit("nobody left the Mac for long enough")
        time.sleep(3)
build, d, win = pathlib.Path(sys.argv[1]).resolve(), pathlib.Path(sys.argv[2]).resolve(), sys.argv[3]; every = int(sys.argv[sys.argv.index("--every") + 1]) if "--every" in sys.argv else 1
here = pathlib.Path(__file__).parent; t = pathlib.Path(tempfile.mkdtemp()); app = t / "Canvas.app/Contents"; (app / "MacOS").mkdir(parents=True); log = t / "clicks"
subprocess.run(["swiftc", "-swift-version", "5", here / "canvas.swift", "-o", app / "MacOS/Canvas"], check=True, capture_output=True)
(app / "Info.plist").write_bytes(plistlib.dumps({"CFBundleIdentifier": "local.ronin.canvas", "CFBundleName": "Canvas", "CFBundleExecutable": "Canvas", "CFBundlePackageType": "APPL"}))
# The app finds its files in itself: a path among its arguments once led the brain to the answers.
(app / "Resources").mkdir(); shutil.copy(d / f"{win}.jpg", app / "Resources/page.jpg"); shutil.copy(d / "spots.json", app / "Resources/page.json"); (app / "Resources/page.txt").write_text(f"{log}\n{win}")
spots = [s for s in json.loads((d / "spots.json").read_text()) if s["window"] == win][::every or 1]
subprocess.run(["open", "-g", "-n", t / "Canvas.app"], check=True); time.sleep(1.2)
args = [build / "Ronin.app/Contents/MacOS/Ronin", "--quiet", "--yes", "--tool", "look_at_screen", '{"app":"Canvas","picture":true}']
if "--look" in sys.argv: args = args[:3] + ["--tool", "look_at_screen", '{"app":"Canvas"}', "--tool", "click", '{"what":"the brush tool"}', "--tool", "look_at_screen", '{"app":"Canvas","picture":true}', "--tool", "look_at_screen", '{"app":"Canvas","picture":true}']; every = 0; spots = []
say = sys.argv[sys.argv.index("--say") + 1] if "--say" in sys.argv else ""
if say: u, m = (here.parent.parent / "brain.local").read_text().split()[:2]; args = args[:3] + ["--brain", u, "--model", m, "--talk" if "--talk" in sys.argv else "--ask", say]; spots = []
for s in spots: args += ["--tool", "click", json.dumps({"what": s["ask"]})]
from types import SimpleNamespace as N
out = t / "out"; began = time.time(); limit = 45
try:
    with open(out, "w") as f:
        q = subprocess.Popen(args, stdout=f, stderr=f, env={"HOME": str(pathlib.Path.home()), "PATH": "/usr/bin:/bin", "RONIN_TRAIL": "1", **{k: v for k, v in os.environ.items() if k.startswith("RONIN_")}, "TMPDIR": tempfile.gettempdir()})
        try:
            while q.poll() is None:
                if "--away" in sys.argv and idle() < 1 and "--drag" not in sys.argv: print("SOMEBODY CAME BACK, stopped"); q.terminate(); q.wait(5); break
                if time.time() - began > limit: raise subprocess.TimeoutExpired("", limit)
                time.sleep(0.3)
        except subprocess.TimeoutExpired: print(f"STOPPED after {limit} s, not finished"); q.terminate(); q.wait(5)
    took = time.time() - began; r = N(stdout=out.read_text(), stderr="")
finally: subprocess.run(["pkill", "-f", str(app / "MacOS/Canvas")])
if say or not every: print(r.stdout, r.stderr[-500:], "\nTHE APP SAW:\n" + (log.read_text() if log.exists() else "nothing"), f"\n{took:.0f} s"); sys.exit()
hits = [tuple(map(int, l.split()[1:])) for l in (log.read_text().splitlines() if log.exists() else []) if l.startswith("down")]; ok = 0
for i, s in enumerate(spots):
    x, y, w, h = s["box"]; p = hits[i] if i < len(hits) else None; good = p is not None and x <= p[0] <= x + w and y <= p[1] <= y + h; ok += good
    if not good: print("  wrong:", s["ask"], "| hit", p, "| box", s["box"])
print(f"{win}: {ok} of {len(spots)} clicks landed in the right place, {len(hits)} clicks arrived, {took / max(1, len(spots)):.1f} s for each with looking again")
if len(hits) != len(spots): print(r.stdout[-1800:], r.stderr[-600:])
ms = [int(m) for m in re.findall(r"in (\d+) ms", r.stdout + r.stderr)]; print("finding took", ms)
