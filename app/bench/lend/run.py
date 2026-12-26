"""Another agent uses Ronin's eyes and hands over MCP: what it gets, what it doesn't, and who says Yes. python3 run.py <build with test modes>. Opens Calculator behind your windows and closes it again."""
import json, os, pathlib, subprocess, sys, tempfile, time
exe = pathlib.Path(sys.argv[1]).resolve() / "Ronin.app/Contents/MacOS/Ronin"; good = bad = 0
def ok(what, x, more=""):
    global good, bad; good += bool(x); bad += not x; print("ok   " if x else "WRONG", what, "" if x else str(more)[:400], flush=True)
class Agent:
    def __init__(s, env, name="Test Agent"):
        s.p = subprocess.Popen([exe, "--mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=env); s.n = 0; s.name = name
    def ask(s, how, **q):
        s.n += 1; s.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": s.n, "method": how, "params": q}) + "\n"); s.p.stdin.flush(); return json.loads(s.p.stdout.readline())
    def hello(s): return s.ask("initialize", protocolVersion="2025-06-18", capabilities={}, clientInfo={"name": s.name})
    def call(s, tool, **a): return s.ask("tools/call", name=tool, arguments=a)["result"]["content"][0]["text"]
    def bye(s): s.p.stdin.close(); s.p.wait(5)
def world(*more, secs=40):
    d = tempfile.mkdtemp(); env = dict(os.environ, RONIN_SOCK=d + "/s"); log = open(d + "/log", "w+")
    p = subprocess.Popen([exe, "--lend", "--quiet", "--for", str(secs), *more], stdout=log, stderr=log, env=env)
    for _ in range(100):
        if os.path.exists(d + "/s"): break
        time.sleep(.1)
    return p, env, log
def end(p): p.terminate(); p.wait(5)

e = dict(os.environ, RONIN_SOCK=tempfile.mkdtemp() + "/none"); a = Agent(e); r = a.hello(); ok("nobody there: it says why", "Settings, General" in r.get("error", {}).get("message", ""), r)
p, env, log = world()
a = Agent(env); r = a.hello()["result"]; ok("the lesson comes with the greeting", "do_steps" in r["instructions"] and "Look once" in r["instructions"], r)
t = [x["name"] for x in a.ask("tools/list")["result"]["tools"]]; ok("nine tools for the screen, no more", len(t) == 9 and "run_command" not in t, t)
r = a.call("open_apps"); ok("no Yes, no tools", r.startswith("The user said no"), r)
r = a.call("run_command", command="echo hi"); ok("a tool that is not lent does not run", "no tool called" in r, r); ok("the pipe closes", a.bye() is None); end(p)
p, env, log = world("--yes"); a, b = Agent(env, "One"), Agent(env, "Two"); a.hello(); b.hello(); was = subprocess.run(["pgrep", "-x", "Calculator"], capture_output=True).returncode == 0
r = a.call("look_at_screen", app="Calculator"); ok("sees a window", "App: Calculator" in r, r)
r = b.call("click", name="5", number=1); ok("another agent does not work in this one's window", "look_at_screen first" in r, r)
t0 = time.time(); r = a.call("do_steps", steps=[{"do": "press", "keys": "escape"}] + [{"do": "press", "keys": k} for k in ("1", "2")] + [{"do": "click", "name": n} for n in ("Multiply", "4")] + [{"do": "press", "keys": "return"}]); ok(f"several steps at once, {time.time() - t0:.1f} s", "6 of 6 steps done" in r and "48" in r, r)
r = a.call("look_at_screen", app="1Password"); ok("password apps stay shut", "App: 1Password" not in r, r)
log.seek(0); s = log.read(); ok("asked for each agent and each app", s.count("use apps on your Mac?") >= 2 and "see and use Calculator" in s, s)
if not was: subprocess.run(["osascript", "-e", 'quit app "Calculator"'])
a.bye(); b.bye(); end(p); print(f"{good} good, {bad} bad"); sys.exit(bad > 0)
