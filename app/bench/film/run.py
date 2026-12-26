#!/usr/bin/env python3
"""Real video jobs in plain sentences. The checks are ffmpeg's, on the finished files; nothing Ronin says counts. Pictures of every result are kept to look at.
app/bench/film/run.py app/build-x <folder for pictures and logs> <LibriSpeech dev-clean-2> [names]"""
import os, pathlib, re, shutil, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
here = pathlib.Path(__file__).resolve().parents[2]; exe = pathlib.Path(sys.argv[1]).resolve() / "Ronin.app/Contents/MacOS/Ronin"; out = pathlib.Path(sys.argv[2]).resolve(); out.mkdir(parents=True, exist_ok=True); url, model = (here / "brain.local").read_text().split()[:2]
F = str(pathlib.Path.home() / "Documents/Ronin Test/film")
def sh(*a, **k): return subprocess.run(a, capture_output=True, **k)
def info(p): r = sh("ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height:format=duration", "-of", "csv=p=0", p, text=True).stdout.split(); w, h = map(int, r[0].strip(",").split(",")[:2]); return float(r[1]), w, h
def loud(p): return float(re.search(r"mean_volume: (-?[\d.]+)", sh("ffmpeg", "-i", p, "-af", "silenceremove=stop_periods=-1:stop_duration=0.3:stop_threshold=-50dB,volumedetect", "-f", "null", "-", text=True).stderr)[1])
def colours(p):
    """The colour in the middle, five times a second, as a row of names."""
    r = sh("ffmpeg", "-v", "error", "-i", p, "-vf", "fps=5,crop=iw/4:ih/4,scale=1:1,format=rgb24", "-f", "rawvideo", "-").stdout; seq = []
    for i in range(0, len(r) - 2, 3):
        a = r[i:i + 3]; hi = [x > 100 for x in a]; hi[1] = hi[1] and (not hi[0] or min(a[:2]) > 200); n = {(1, 0, 0): "red", (0, 1, 0): "green", (0, 0, 1): "blue", (1, 1, 0): "yellow"}.get(tuple(map(int, hi))); n = n if max(a) - min(a) > 100 else None
        if n and (not seq or seq[-1] != n): seq.append(n)
    return seq
def grey(p): r = sh("ffmpeg", "-v", "error", "-i", p, "-vf", "fps=2,scale=16:9,format=rgb24", "-f", "rawvideo", "-").stdout; return max(max(r[i:i + 3]) - min(r[i:i + 3]) for i in range(0, len(r) - 2, 3)) < 14
def dark(p, end):
    d = info(p)[0]; t = 0.0 if not end else d - 0.07; r = sh("ffmpeg", "-v", "error", "-ss", str(max(0, t)), "-i", p, "-frames:v", "1", "-vf", "scale=8:8,format=gray", "-f", "rawvideo", "-").stdout; return bool(r) and max(r) < 60
def white(p, t, top):
    """How much of the upper or lower part is white, as letters are."""
    r = sh("ffmpeg", "-v", "error", "-ss", str(t), "-i", p, "-frames:v", "1", "-vf", f"crop=iw:ih*0.3:0:{'ih*0.05' if top else 'ih*0.65'},format=gray", "-f", "rawvideo", "-").stdout; return sum(x > 248 for x in r) / max(1, len(r))
def mid(p, t): r = sh("ffmpeg", "-v", "error", "-ss", str(t), "-i", p, "-frames:v", "1", "-vf", "crop=iw:ih*0.3:0:ih*0.35,format=gray", "-f", "rawvideo", "-").stdout; return sum(x > 248 for x in r) / max(1, len(r))
def low(p, t): r = sh("ffmpeg", "-v", "error", "-ss", str(t), "-i", p, "-frames:v", "1", "-vf", "crop=iw:ih*0.13:0:ih*0.85,format=gray", "-f", "rawvideo", "-").stdout; return sum(x > 248 for x in r) / max(1, len(r))
def clean(p): m = re.search(r"histogram_0db: (\d+)", sh("ffmpeg", "-i", p, "-af", "volumedetect", "-f", "null", "-", text=True).stderr); return not m or int(m[1]) < 40
def said(p):
    r = sh(exe, "--quiet", "--yes", "--cut", "20000", "--tool", "watch_video", f'{{"paths":"{p}"}}', text=True).stdout; return " ".join(re.findall(r"^\[[\d.:]+-[\d.:]+\] (.*)", r, re.M)).lower()
def songs(p): r = sh("ffmpeg", "-i", p, "-af", "bandpass=f=220:width_type=h:w=20,volumedetect", "-f", "null", "-", text=True).stderr; return float(re.search(r"mean_volume: (-?[\d.]+)", r)[1]) > -55
J = {
 "talk": [(f"the video {F}/talk.mp4 has long pauses and is much too quiet. cut the pauses out, make it louder and put captions on it, save it as {F}/talk-short.mp4", "talk-short.mp4", {"the pauses are gone (21 s before)": lambda p: 11 < info(p)[0] < 14.8, "much louder": lambda p: loud(p) > loud(F + "/talk.mp4") + 10, "the sound does not crack": clean, "nothing that was said is lost": lambda p: all(w in said(p) for w in ("little girl", "door", "king", "friends", "send him away")), "captions are in the picture": lambda p: white(p, 2, False) > .004}),
          (f"nice, now make an upright version for phones out of it with the title My First Talk for the first three seconds, call it {F}/talk-phone.mp4", "talk-phone.mp4", {"upright": lambda p: abs(info(p)[1] / info(p)[2] - 9 / 16) < .02, "the title is there": lambda p: white(p, 1.5, True) > .01, "and goes away": lambda p: white(p, 5, True) < white(p, 1.5, True) / 3, "captions are there": lambda p: white(p, 2, False) > .003, "and only once": lambda p: low(p, 2) < .002, "the sound does not crack": clean})],
 "order": [(f"in {F}/scenes.mp4 throw out the green part and put the yellow part at the beginning. save as {F}/scenes-new.mp4", "scenes-new.mp4", {"yellow, red, blue": lambda p: colours(p) == ["yellow", "red", "blue"], "nine seconds": lambda p: abs(info(p)[0] - 9) < .3}),
           (f"make it black and white, and let it fade in and out. new file {F}/scenes-bw.mp4", "scenes-bw.mp4", {"no colour left": grey, "starts dark": lambda p: dark(p, 0), "ends dark": lambda p: dark(p, 1), "nine seconds": lambda p: abs(info(p)[0] - 9) < .3})],
 "join": [(f"put {F}/phone.mp4 and {F}/scenes.mp4 together into one wide video with a soft change between them and {F}/song.m4a quietly under it all, save as {F}/both.mp4", "both.mp4", {"about 15.5 seconds": lambda p: 14.8 < info(p)[0] < 16.2, "wide": lambda p: info(p)[1] > info(p)[2], "all scenes in order": lambda p: colours(p)[-4:] == ["red", "green", "blue", "yellow"], "the music is under it": songs}),
          (f"the blue part is too long, play only that part three times as fast. save it as {F}/both2.mp4", "both2.mp4", {"two seconds shorter": lambda p: abs(info(F + "/both.mp4")[0] - info(p)[0] - 2) < .5, "blue is still there": lambda p: "blue" in colours(p)})],
 "photos": [(f"make a slideshow for instagram stories from the photos in {F}/trip, 3 seconds each, with {F}/song.m4a under it, soft changes, and the title Our Trip on the first photo. save as {F}/trip.mp4", "trip.mp4", {"upright": lambda p: abs(info(p)[1] / info(p)[2] - 9 / 16) < .02, "all four in order": lambda p: colours(p) == ["red", "green", "blue", "yellow"], "about 12 seconds": lambda p: 9.5 < info(p)[0] < 13.5, "the music is under it": songs, "the title is on the first one": lambda p: white(p, 1.2, True) + mid(p, 1.2) + white(p, 1.2, False) > .01})],
 "um": [(f"clean up what I say in {F}/um.mp4, take out all the ums and uhs, and save it as {F}/um-clean.mp4", "um-clean.mp4", {"shorter": lambda p: info(p)[0] < info(F + "/um.mp4")[0] - 1, "no um is left": lambda p: not re.search(r"\b(um|uh|uhm)\b", said(p)), "nothing else is lost": lambda p: all(w in said(p) for w in ("think", "start", "project", "monday", "show", "team", "friday")), "the sound does not crack": clean})],
 "find": [(f"in {F}/talk.mp4 keep only what is said from the king on to the end, and save it as {F}/king.mp4", "king.mp4", {"starts with the king": lambda p: "king" in " ".join(said(p).split()[:4]), "the girl is gone": lambda p: "girl" not in said(p), "the end is there": lambda p: "do so" in said(p)})],
}
def one(n):
    log = out / f"{n}.txt"; t = time.time(); say = "|".join(x for s, _, _ in J[n] for x in (s, "end")); lines = []; good = True
    with open(log, "w") as f:
        try: subprocess.run([exe, "--quiet", "--yes", "--brain", url, "--model", model, "--talk", say], stdout=f, stderr=f, env=dict(os.environ, RONIN_TRAIL="1"), timeout=700)
        except subprocess.TimeoutExpired: good = False; lines.append("   WRONG ran out of time")
    secs = time.time() - t
    for s, f, checks in J[n]:
        p = f"{F}/{f}"
        for what, ok in checks.items():
            try: r = bool(ok(p))
            except Exception as x: r = False; what += f" ({type(x).__name__})"
            good &= r; lines.append(f"   {'ok   ' if r else 'WRONG'} {f}: {what}")
        if os.path.exists(p): d = info(p)[0]; sh("ffmpeg", "-v", "error", "-y", "-i", p, "-vf", f"fps={12 / d:.4f},scale=-2:200,tile=6x2", "-frames:v", "1", str(out / (f + ".png")))
    return n, secs, good, lines
shutil.rmtree(F, ignore_errors=True); subprocess.run([sys.executable, str(pathlib.Path(__file__).with_name("make.py")), F, sys.argv[3]], check=True, stdout=subprocess.DEVNULL); was = {f: sh("shasum", f"{F}/{f}").stdout for f in os.listdir(F) if os.path.isfile(f"{F}/{f}")}
names = sys.argv[4:] or list(J)
with ThreadPoolExecutor(2) as e:
    k = 0
    for n, s, good, l in e.map(one, names): k += good; print(f"{'GOOD ' if good else 'WRONG'} {n}, {s:.0f} s", *l, sep="\n", flush=True)
print(f"{k} of {len(names)} right. The originals are {'untouched' if all(sh('shasum', f'{F}/{f}').stdout == h for f, h in was.items()) else 'CHANGED'}.")
