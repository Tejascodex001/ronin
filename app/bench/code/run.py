#!/usr/bin/env python3
"""Real bugs from real projects. Each project is set back to just before a fix; Ronin gets the bug as a user would tell it.
Afterwards tests he never saw decide: the ones that came with the real fix, or a check of our own.

  python3 run.py prepare all                      fetch and set up (needs the internet, and the tools of each language)
  python3 run.py prove all                        do the hidden tests fail before the fix and pass after it?
  python3 run.py work axum --app <Ronin binary>   let him work, then check
  python3 run.py check axum                       only check what is there now
"""
import contextlib, json, os, pathlib, re, shutil, subprocess, sys, tempfile, time
# Not in Documents: Docker may not read there, and just hangs.
here = pathlib.Path(__file__).resolve().parent; HOME = pathlib.Path.home()
work = HOME / "Ronin Bench/code"; store = pathlib.Path(os.environ.get("RONIN_BENCH_CACHE", HOME / "Library/Caches/ronin-bench"))
tasks = json.loads((here / "tasks.json").read_text())
env = {**os.environ, "PATH": f"{HOME}/.cargo/bin:{os.environ['PATH']}", "CI": "1", "npm_config_update_notifier": "false"}

def sh(c, cwd, limit=900):
    try: r = subprocess.run(["/bin/zsh", "-c", c], cwd=cwd, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=limit); return r.returncode, r.stdout + r.stderr
    except subprocess.TimeoutExpired: return 124, f"took longer than {limit} s"
def must(c, cwd, limit=900):
    n, o = sh(c, cwd, limit)
    if n: sys.exit(f"failed: {c}\n{o[-3000:]}")
    return o
def source(t):
    "The project's history, fetched once."
    d = store / t["repo"].replace("/", "_")
    if not d.exists(): store.mkdir(parents=True, exist_ok=True); must(f"git clone -q --filter=blob:none https://github.com/{t['repo']}.git '{d}'", store, 600)
    return d
def upstream(t, path): return must(f"git show {t['fix']}:'{path}'", source(t))

def prepare(n, t):
    d = work / n
    if d.exists(): sys.exit(f"{d} is there already. Look at it and move it away first.")
    if "made" in t: shutil.copytree(here / "made" / n / "files", d)
    else: d.mkdir(parents=True); must(f"git archive {t['fix']}~1 | tar x -C '{d}'", source(t))
    # A history of one commit: he can't look up the fix, and we see exactly what he changed.
    must("git init -q && git add -A && git -c user.name=bench -c user.email=bench@localhost commit -qm start", d)
    (d / ".git/info/exclude").open("a").write("\n.venv/\nnode_modules/\ntarget/\n"); t0 = time.time(); must(t.get("setup", "true"), d, 1500); print(f"{n}: ready in {time.time() - t0:.0f} s, {d}", flush=True)

def check(n, t, d):
    "On a copy, so the hidden tests never end up where he can see them. The copy shares the disk space of the original."
    c = pathlib.Path(f"{d}.checked"); shutil.rmtree(c, ignore_errors=True); must(f"cp -cRp '{d}' '{c}'", work); why = []
    try:
        for p in t.get("tests", []): (c / p).parent.mkdir(parents=True, exist_ok=True); (c / p).write_text(upstream(t, p))
        for i in t.get("inject", []):
            # Rust keeps tests in the same file as the code, so only the new test function moves over, to the end of his tests.
            m = re.search(r"( *#\[(?:crate|tokio)::test[^\n]*\n(?: *#\[[^\n]*\n)*)? *async fn " + i["fn"] + r"\b.*?\n    }\n", upstream(t, i["file"]), re.S); s = (c / i["file"]).read_text()
            s = re.sub(r"( *#\[(?:crate|tokio)::test[^\n]*\n)? *async fn " + i["fn"] + r"\b.*?\n    }\n", "", s, flags=re.S); e = s.rstrip().rfind("}"); (c / i["file"]).write_text(s[:e] + m.group(0) + "}\n")
        for name, cmd in t["check"].items():
            r, o = sh(cmd.replace("{bench}", str(here)).replace("{store}", str(store)), c)
            if r: why.append(f"{name}: " + " | ".join(x.strip() for x in o.strip().splitlines()[-40:] if re.search(r"fail|error|expected|DIFFERENT|crash|left|right|longer", x, re.I))[:600])
    finally: shutil.rmtree(c, ignore_errors=True)
    return why

def prove(n, t):
    d = work / n; before = check(n, t, d)
    if "made" in t:
        # "gone" are files that the right answer renames or removes.
        g = pathlib.Path(tempfile.mkdtemp(prefix="ronin-prove-")) / n; must(f"cp -cRp '{d}' '{g}'", work); [must(f"rm -rf {x}", g) for x in t.get("gone", [])]
        for f in (here / "made" / n / "solution").rglob("*"):
            if f.is_file(): x = g / f.relative_to(here / "made" / n / "solution"); x.unlink(missing_ok=True); x.parent.mkdir(parents=True, exist_ok=True); shutil.copy2(f, x)
        after = check(n, t, g); shutil.rmtree(g.parent)
        print(f"{n}: before the fix {'FAILS as it should' if before else 'PASSES, so the check is worthless'}; after it {'passes' if not after else 'STILL FAILS'}", flush=True); [print("   ", x[:500]) for x in (before + ["--"] + after)]; return
    must(f"git -C '{source(t)}' diff {t['fix']}~1 {t['fix']} -- " + " ".join(f"'{x}'" for x in t["code"]) + f" > '{d}.patch'", work)
    must(f"git apply '{d}.patch'", d)
    try: after = check(n, t, d)
    finally: must(f"git apply -R '{d}.patch'", d); os.remove(f"{d}.patch")
    print(f"{n}: before the fix {'FAILS as it should' if before else 'PASSES, so the check is worthless'}; after it {'passes' if not after else 'STILL FAILS'}", flush=True); [print("   ", x[:300]) for x in (before + ["--"] + after)]

def go(n, t, app, extra):
    d = work / n; brain = (here / "../../brain.local").read_text().split()[0]; out = work / f"{n}.log"; t0 = time.time()
    # Out of time is no reason not to look at what is there: the check still says whether the bug is gone.
    late = ""
    with out.open("w") as f, contextlib.suppress(subprocess.TimeoutExpired):
        late = "out of time, "; subprocess.run([app, "--quiet", "--brain", brain, *extra, "--ask", t["prompt"].replace("{DIR}", str(d)) + " Do it yourself, not through T3 Code."], stdout=f, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, timeout=t.get("seconds", 3600), env=env); late = ""
    s = out.read_text().replace(brain, "SERVER"); out.write_text(s); took = time.time() - t0; why = check(n, t, d)
    print(f"{'pass' if not why else 'FAIL'}  {n}  {took / 60:.1f} min  {s.count('  brain:')} thoughts  {late}changed: " + sh("git add -AN; git diff --stat | tail -1", d)[1].strip(), flush=True); [print("   ", x) for x in why]

a = sys.argv[1:]; what, names = a[0], list(tasks) if a[1] == "all" else a[1].split(",")
for n in names:
    t = tasks[n]
    if what == "prepare": prepare(n, t)
    elif what == "prove": prove(n, t)
    elif what == "check": w = check(n, t, work / n); print("pass" if not w else "FAIL", n, *w, sep="\n  ")
    elif what == "work": go(n, t, os.path.abspath(a[a.index("--app") + 1]), ["--yes"] if "--yes" in a else [])
