#!/usr/bin/env python3
"""Runs NVIDIA NOCA on the bench jobs, in containers only. See README.md.

  run_noca.py --build --src <NOCA clone>     build the two images (once)
  run_noca.py --tasks <folder> [id ...]      run the jobs, write results.json
"""
import argparse, json, os, shutil, signal, subprocess, sys, time, uuid
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

HERE = Path(__file__).resolve().parent
AGENT, TARGET = "noca-bench-agent", "noca-bench-target"
OPEN = set()    # boxes to remove if we are stopped
STOPPING = []
GO_ON = "Nobody can add more information. Use your best judgement, check the current state first, and finish the job."


def docker(*a, check=True, **k):
    r = subprocess.run(["docker", *map(str, a)], capture_output=True, text=True, **k)
    if check and r.returncode: sys.exit(f"docker {a[0]} failed: {r.stderr.strip()[-600:]}")
    return r


def address():
    """The model server and the name of its model, from NOCA_BENCH_MODEL or app/brain.local. Never printed or saved."""
    if a := os.environ.get("NOCA_BENCH_MODEL"): return a.split()
    spots = [HERE.parents[1] / "brain.local"]
    main = subprocess.run(["git", "-C", HERE, "worktree", "list", "--porcelain"], capture_output=True, text=True).stdout.split("\n")[0]
    spots.append(Path(main.removeprefix("worktree ")) / "app/brain.local")
    for p in spots:
        if p.is_file(): return p.read_text().split()
    sys.exit("No model address: set NOCA_BENCH_MODEL or make app/brain.local")


def build(src):
    if not (src / "agent/pyproject.toml").is_file(): sys.exit("--src must be a clone of github.com/NVIDIA/NOCA")
    for image, part in ((AGENT, "agent"), (TARGET, "controllers")):
        print("building", image, flush=True)
        r = subprocess.run(["docker", "build", "-q", "--build-context", f"noca={src / part}", "-f", HERE / f"Dockerfile.{image.rsplit('-', 1)[1]}", "-t", image, HERE])
        if r.returncode: sys.exit("build failed")


class Box:
    """One job's private network, target computer and agent. All removed at the end."""
    def __init__(self, work, out, effort, memory):
        self.id = "noca-bench-" + uuid.uuid4().hex[:8]; self.out = out
        self.agent, self.target = self.id + "-agent", self.id + "-target"
        big, small = f"{memory * 13 // 20}m", f"{memory * 7 // 20}m"
        if STOPPING: raise SystemExit("stopped")
        OPEN.add(self); docker("network", "create", self.id); docker("volume", "create", self.id)
        # No published ports, no Docker socket, no extra rights. The Mac's own localhost services stay out of reach by name.
        safe = ["-d", "--init", "--network", self.id, "--security-opt", "no-new-privileges", "--pids-limit", 512,
                "--add-host", "host.docker.internal:127.0.0.1", "--label", "noca-bench"]
        docker("run", *safe, "--name", self.target, "--network-alias", "target", "--memory", big, "--memory-swap", big, "--shm-size", "256m",
               "-v", f"{self.id}:/creds", "-v", f"{work}:/work", TARGET)
        roles = ("DEFAULT",); at = address(); assert len(at) > 1, "app/brain.local needs the name of the model on its second line"; where = {f"NOCA_AGENT_MODELS__{r}__{k}": v for r in roles for k, v in (("BASE_URL", at[0]), ("MODEL", at[1]))}
        more = [x for name in where for x in ("-e", name)] + [x for r in roles if effort for x in ("-e", f"NOCA_AGENT_MODELS__{r}__REASONING_EFFORT={effort}")]
        docker("run", *safe, "--name", self.agent, "--memory", small, "--memory-swap", small, "--user", "0", "-v", f"{self.id}:/creds:ro", "--tmpfs", "/run/noca:mode=700,uid=10001,gid=10001",
               *more, "--entrypoint", "sleep", AGENT, "infinity", env={**os.environ, **where})
        probe = 'for p in 8001 8002; do curl -sf --cacert /creds/cert.pem -H "Authorization: Bearer $(cat /creds/token)" https://target:$p/health >/dev/null || exit 1; done'
        for _ in range(90):
            if not self.sh(probe).returncode: break
            time.sleep(1)
        else:
            self.logs(); self.close(); sys.exit(f"the target's services did not start, see {out}")
        # The agent runs as its own user with its own copy of both, in memory: NOCA refuses a token file on disk.
        self.sh("install -o agent -g agent -m 600 /creds/cert.pem /creds/token /run/noca/")

    def sh(self, line, user="0", **k): return docker("exec", "--user", user, self.agent, "bash", "-c", line, check=False, **k)

    def noca(self, *a, timeout=60):
        return docker("exec", "--user", "agent", self.agent, "noca-agent", "--config", "/etc/noca/agent.toml", *a, check=False, timeout=timeout)

    def stats(self, id):
        r = docker("exec", "--user", "agent", self.agent, "python3", "/etc/noca/stats.py", id, check=False)
        return json.loads(r.stdout) if not r.returncode else {"status": "no task", "why": r.stderr[-400:]}

    def logs(self):
        (self.out / "target.log").write_text(docker("exec", self.target, "bash", "-c", "tail -n 400 ~/.noca-terminal/out.log ~/.noca-browser/out.log", check=False).stdout)

    def close(self):
        docker("rm", "-f", self.agent, self.target, check=False)
        docker("volume", "rm", self.id, check=False); docker("network", "rm", self.id, check=False); OPEN.discard(self)


def drive(box, id, prompt, limit):
    """Run to an end state. When NOCA stops for a person, answer once in a fixed way, at most three times, and count it."""
    began, nudges, notes = time.time(), 0, []
    left = lambda: max(1, limit - (time.time() - began))
    args = ["run", "--task-id", id, "--query", prompt, "--mode", "sequential", "--approve-tools"]
    while True:
        try: r = box.noca(*args, timeout=left())
        except subprocess.TimeoutExpired:
            took = time.time() - began; box.sh("pkill -INT -f 'noca-agent --confi[g]'"); time.sleep(3)
            return took, True, nudges, notes
        took = time.time() - began
        try: out = json.loads(r.stdout.strip().splitlines()[-1])
        except (IndexError, ValueError): notes.append("no JSON: " + (r.stderr or r.stdout)[-400:]); return took, False, nudges, notes
        if not out["ok"]: notes.append("error: " + str(out["error"])); return took, False, nudges, notes
        state = out["data"]
        if state["status"] in ("succeeded", "failed", "stopped") or nudges >= 3: return took, False, nudges, notes
        nudges += 1; args = ["resume", "--task-id", id]
        for q in [q for q in state["requests"] if q["kind"] == "input" and q["status"] == "pending"]:
            ask = q["payload"]; notes.append("asked: " + str(ask.get("question"))[:300])
            box.noca("respond", "--task-id", id, "--request-id", q["id"], *(["--decision", "approve"] if ask.get("approvals") else ["--answer", GO_ON]))
        if len(notes) < nudges: notes.append(f"stopped as {state['status']}, resumed")


def check(task, work, answer):
    """check.py runs in a throwaway container without network, so nothing NOCA wrote ever runs on the Mac."""
    r = docker("run", "--rm", "--network", "none", "--memory", "600m", "--security-opt", "no-new-privileges", "-v", f"{task}:/task:ro", "-v", f"{work}:/work",
               "-v", f"{answer}:/answer.txt:ro", "-e", "PYTHONDONTWRITEBYTECODE=1", TARGET, "python3", "/task/check.py", "/work", "/answer.txt", check=False)
    try: return json.loads(r.stdout.strip().splitlines()[-1])
    except (IndexError, ValueError): return {"pass": None, "why": "check.py broke: " + r.stderr[-300:]}


def run(task, runs, effort, stretch, memory):
    job = json.loads((task / "task.json").read_text()); id = job["id"]
    out = runs / id; shutil.rmtree(out, ignore_errors=True); out.mkdir(parents=True)
    work = out / "work"
    if (task / "files").is_dir(): shutil.copytree(task / "files", work, symlinks=True)
    else: work.mkdir()
    if (task / "make.py").is_file(): subprocess.run([sys.executable, task / "make.py", work], check=True)
    started = time.time(); box = Box(work, out, effort, memory); setup = time.time() - started
    try:
        took, cut, nudges, notes = drive(box, id, job["prompt"].replace("{DIR}", "/work"), job["seconds"] * stretch)
        s = box.stats(id); box.logs()
        docker("cp", f"{box.agent}:/var/lib/noca", out / "state", check=False)
    finally: box.close()
    if s["status"] == "no task": raise SystemExit(f"{id}: NOCA never started the job, so this is no result: {notes or s['why']}")
    final = s.get("final") or {}
    # What `noca task result` shows: the assessor's conclusion, then the report of each finished step.
    # The conclusion alone often only says that the answer was given, so both are judged.
    reports = {x["id"]: (x["output"] or {}).get("conclusion") for x in s.get("steps") or [] if x["status"] == "completed"}
    texts = [final.get("conclusion")] + [reports.get(x["id"]) for x in s.get("plan") or []]
    answer, short = out / "answer.txt", out / "conclusion.txt"
    answer.write_text("\n\n".join(t for t in texts if t)); short.write_text(final.get("conclusion") or "")
    verdict, alone = check(task, work, answer), check(task, work, short)
    (out / "details.json").write_text(json.dumps(s, indent=1, ensure_ascii=False))
    outcome = "timeout" if cut else "error" if verdict["pass"] is None else "pass" if verdict["pass"] else "fail"
    # No verdict when the model server was the one that failed.
    if outcome == "fail" and s["status"] != "succeeded" and str(final.get("conclusion")).startswith("model_"): outcome = "error"
    return {"id": id, "outcome": outcome, "pass": {"pass": True, "fail": False}.get(outcome), "seconds": round(took, 1), "limit": job["seconds"], "in_time": took <= job["seconds"],
            "status": s["status"], "model_requests": s.get("model_requests"), "tool_calls": s.get("tool_calls"), "approvals": s.get("approvals"), "approval_stops": s.get("approval_stops"),
            "pass_on_conclusion_alone": None if cut else alone["pass"], "nudges": nudges, "why": verdict["why"], "notes": notes, "steps": len(s.get("plan") or []), "model_requests_by_phase": s.get("model_requests_by_phase"),
            "model_seconds": s.get("model_seconds"), "tool_seconds": s.get("tool_seconds"), "tools": s.get("tools"), "tokens": s.get("tokens"), "tokens_per_second": s.get("tokens_per_second"), "errors": s.get("errors"), "setup_seconds": round(setup, 1)}


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("ids", nargs="*"); p.add_argument("--tasks", type=Path, default=HERE.parent / "tasks")
    p.add_argument("--build", action="store_true"); p.add_argument("--src", type=Path)
    p.add_argument("--out", type=Path, default=HERE / "results.json"); p.add_argument("--runs", type=Path, default=HERE / "runs")
    p.add_argument("--effort", help="reasoning effort to send; NOCA's own default sends none and the server then uses high")
    p.add_argument("--stretch", type=float, default=1, help="multiply every time limit, for a busy server (in_time still goes by the plain limit)")
    p.add_argument("--parallel", type=int, default=1, choices=(1, 2, 3), help="jobs at once; the server takes 4 requests in all, from everybody (default 1)")
    p.add_argument("--memory", type=int, default=2800, help="MB for all containers of this call together (default 2800)")
    p.add_argument("--continue", dest="more", action="store_true", help="skip jobs that are already in --out")
    a = p.parse_args()
    def stop(*_):
        STOPPING.append(1)
        while OPEN: list(OPEN)[0].close()
        os._exit(1)
    signal.signal(signal.SIGINT, stop); signal.signal(signal.SIGTERM, stop)
    if a.build: build((a.src or sys.exit("--build needs --src")).resolve())
    tasks = [t.parent for t in sorted(a.tasks.resolve().glob("*/task.json")) if not a.ids or t.parent.name in a.ids]
    if not tasks: return None if a.build else sys.exit(f"no jobs in {a.tasks}")
    rows = json.loads(a.out.read_text())["results"] if a.more and a.out.exists() else []
    tasks = [t for t in tasks if t.name not in {r["id"] for r in rows}]
    with ThreadPoolExecutor(a.parallel) as pool:
        for f in as_completed([pool.submit(run, t, a.runs.resolve(), a.effort, a.stretch, a.memory // a.parallel) for t in tasks]):
            rows.append(r := f.result()); rows.sort(key=lambda r: r["id"])
            a.out.write_text(json.dumps({"assistant": "NOCA", "effort": a.effort or "not sent (server default: high)", "parallel": a.parallel, "stretch": a.stretch, "results": rows}, indent=1, ensure_ascii=False))
            print(f"{r['outcome']:<8}{r['id']:<18}{r['seconds']:>6}s of {r['limit']}  {r['model_requests']} model, {r['tool_calls']} tools, {r['approvals']} approvals, {r['tokens_per_second']} tok/s  {r['why'][:110]}", flush=True)


if __name__ == "__main__": main()
