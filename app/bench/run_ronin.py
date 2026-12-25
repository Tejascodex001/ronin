#!/usr/bin/env python3
"""Gives every job in tasks/ to Ronin, checks the outcome, writes results.json and prints a table. See README.md."""
import argparse, json, os, re, shutil, signal, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import Lock

HERE = Path(__file__).resolve().parent
WORK = Path.home() / "Documents/Ronin Bench"
# These are jobs about files. Lines like these mean Ronin turned to an app or the screen, so the job is stopped.
STRAYED = re.compile(r"^  (?:step: Opening .*|silent: (?!Checking that it's all done).*|(?:open_app|look_at_screen|click|type_text): .*)$", re.M)


def options():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--app", type=Path, default=HERE.parent / "build/Ronin.app/Contents/MacOS/Ronin", help="the Ronin binary")
    p.add_argument("--only", help="job ids, separated by commas")
    p.add_argument("--repeat", type=int, default=1, help="how often each job is done")
    p.add_argument("--parallel", type=int, default=1, help="jobs at the same time (the DeepSeek server takes 4 requests in all)")
    p.add_argument("--stretch", type=float, default=1, help="multiply every time limit, for a busy server")
    p.add_argument("--run", default=time.strftime("%Y-%m-%d-%H%M%S"), help="name of this run")
    p.add_argument("--yes", action="store_true", help="answer Ronin's questions with yes; without it they are refused")
    p.add_argument("--clean", action="store_true", help="remove the work folders at the end")
    return p.parse_args()


def brain(app):
    """The server address, from the brain.local nearest above the binary or this folder. It is never written anywhere."""
    for d in [*app.resolve().parents, *HERE.parents]:
        if (d / "brain.local").is_file():
            return (d / "brain.local").read_text().split()[0]
    sys.exit("There is no brain.local with the address of the server above " + str(app))


def stop(p):
    """Ends Ronin and what he started."""
    for s in (signal.SIGTERM, signal.SIGKILL):
        try:
            os.killpg(p.pid, s)
            p.wait(5)
        except (ProcessLookupError, PermissionError):
            return
        except subprocess.TimeoutExpired:
            pass


def read(log):
    """Who answered and what: the text between "RONIN (DeepSeek): " and "  (12.34s)", without the found files listed below it."""
    m = re.search(r"^RONIN \((.*?)\): ?(.*?)\n  \(\d+\.\d\ds\)\s*\Z", log, re.S | re.M)
    if not m:
        return None, ""
    lines = m[2].split("\n")
    while lines and re.match(r"   - .* \| |  claude process ", lines[-1]):
        lines.pop()
    return m[1], "\n".join(lines).strip()


def job(o, address, task, n, logs):
    id, limit = task["id"], task["seconds"] * o.stretch
    work = WORK / o.run / (str(n) if o.repeat > 1 else "") / id
    work.parent.mkdir(parents=True, exist_ok=True)
    shutil.copytree(HERE / "tasks" / id / "files", work)
    cmd = [str(o.app), "--quiet", *(["--yes"] if o.yes else []), "--brain", address, "--ask", task["prompt"].replace("{DIR}", str(work))]
    logfile, start, late, strayed = logs / f"{id}-{n}.log", time.time(), False, None
    with open(logfile, "wb") as out:
        p = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT, cwd=work.parent, start_new_session=True)
        try:
            while p.poll() is None and not (late or strayed):
                time.sleep(0.3)
                late = time.time() - start > limit
                strayed = STRAYED.search(logfile.read_text(errors="replace"))
        finally:
            if p.poll() is None:
                stop(p)
    seconds = time.time() - start
    log = logfile.read_text(errors="replace").replace(address, "<server>")
    logfile.write_text(log)
    by, answer = read(log)
    (logs / f"{id}-{n}.answer.txt").write_text(answer)
    r = {"id": id, "run": n, "outcome": "", "pass": None, "seconds": round(seconds, 1),
         "tools": len(re.findall(r"^  \w+: \d+\.\d s$", log, re.M)), "asks": len(re.findall(r"^  asks:", log, re.M)), "why": ""}
    if strayed:
        r.update(outcome="strayed", why=f"stopped, it left the files: {strayed[0].strip()}")
    elif late:
        r.update(outcome="timeout", why=f"not finished after {limit:.0f} s")
    elif by is None or "DeepSeek" not in by:
        r.update(outcome="error", why=f"no answer from the brain: {(answer or log.strip()[-200:])!r}")
    else:
        c = subprocess.run([sys.executable, HERE / "tasks" / id / "check.py", work, logs / f"{id}-{n}.answer.txt"], capture_output=True, text=True)
        try:
            v = json.loads(c.stdout)
            r.update(outcome="pass" if v["pass"] else "fail", why=v["why"])
            r["pass"] = v["pass"]
        except ValueError:  # the check itself broke on what it found; that needs a look, not a verdict
            r.update(outcome="error", why="check.py broke: " + c.stderr.strip()[-200:])
    return r


def table(results):
    print(f"\n{'job':<18}{'result':<16}{'seconds':>8}{'tools':>7}{'asks':>6}  why (last one that did not pass)")
    for id in dict.fromkeys(r["id"] for r in results):
        rs = [r for r in results if r["id"] == id]
        judged = [r for r in rs if r["pass"] is not None]
        text = f"{sum(r['pass'] for r in judged)}/{len(judged)}" + "".join(f" +{k} {w}" for w in ("strayed", "timeout", "error") if (k := sum(r["outcome"] == w for r in rs)))
        mean = lambda k: sum(r[k] for r in rs) / len(rs)
        why = [r["why"] for r in rs if not r["pass"]]
        print(f"{id:<18}{text:<16}{mean('seconds'):>8.0f}{mean('tools'):>7.1f}{mean('asks'):>6.1f}  {(why or [''])[-1][:110]}")
    judged = [r for r in results if r["pass"] is not None]
    print(f"\n{sum(r['pass'] for r in judged)} of {len(judged)} right; {len(results) - len(judged)} without a verdict (strayed, timeouts, errors)")


def main():
    o = options()
    o.app = o.app.expanduser().resolve()
    if not o.app.is_file():
        sys.exit(f"There is no Ronin at {o.app}")
    tasks = [json.loads(p.read_text()) for p in sorted((HERE / "tasks").glob("*/task.json"))]
    if o.only:
        wanted = o.only.split(",")
        if unknown := set(wanted) - {t["id"] for t in tasks}:
            sys.exit(f"No such job: {', '.join(sorted(unknown))}")
        tasks = [t for t in tasks if t["id"] in wanted]
    address, logs, lock, results = brain(o.app), HERE / "runs" / o.run, Lock(), []
    if (WORK / o.run).exists() or logs.exists():
        sys.exit(f"There already is a run called {o.run}")
    logs.mkdir(parents=True)

    def one(what):
        r = job(o, address, what[1], what[0], logs)
        with lock:
            results.append(r)
            results.sort(key=lambda r: (r["id"], r["run"]))
            (logs / "results.json").write_text(json.dumps({"assistant": "Ronin", "run": o.run, "parallel": o.parallel, "stretch": o.stretch, "results": results}, indent=1, ensure_ascii=False) + "\n")
            print(f"{r['outcome']:<8}{r['id']} ({r['run']}) {r['seconds']:.0f} s  {'' if r['pass'] else r['why'][:200]}", flush=True)

    with ThreadPoolExecutor(o.parallel) as pool:
        list(pool.map(one, [(n, t) for n in range(1, o.repeat + 1) for t in tasks]))
    table(results)
    print(f"written: {logs / 'results.json'}")
    if o.clean:
        shutil.rmtree(WORK / o.run)


if __name__ == "__main__":
    main()
