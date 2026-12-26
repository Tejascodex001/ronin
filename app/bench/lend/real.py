"""A real agent uses Ronin's eyes and hands: Claude Code or Codex, with your own login, does a small job in Calculator and is told nothing about how the tools work. python3 real.py <build with test modes> [claude|codex]"""
import json, os, pathlib, re, subprocess, sys, tempfile, time
exe = pathlib.Path(sys.argv[1]).resolve() / "Ronin.app/Contents/MacOS/Ronin"; who = sys.argv[2] if len(sys.argv) > 2 else "claude"
d = tempfile.mkdtemp(); env = dict(os.environ, RONIN_SOCK=d + "/s"); log = open(d + "/log", "w+"); was = subprocess.run(["pgrep", "-x", "Calculator"], capture_output=True).returncode == 0
p = subprocess.Popen([exe, "--lend", "--quiet", "--yes", "--for", "170"], stdout=log, stderr=log, env=env)
for _ in range(100):
    if os.path.exists(d + "/s"): break
    time.sleep(.1)
job = "In the Calculator app on this Mac, clear it, work out 48 times 27 by using the app itself, then answer with only the number it shows."; e = {k: v for k, v in env.items() if k not in ("CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT")}; t = time.time()
if who == "claude": a = ["claude", "-p", job, "--model", "sonnet", "--no-session-persistence", "--strict-mcp-config", "--mcp-config", json.dumps({"mcpServers": {"ronin": {"command": str(exe), "args": ["--mcp"], "env": {"RONIN_SOCK": d + "/s"}}}}), "--allowedTools", "mcp__ronin", "--disallowedTools", "Bash"]
else: a = ["codex", "exec", "--skip-git-repo-check", "--sandbox", "read-only", "-c", f'mcp_servers.ronin.command="{exe}"', "-c", 'mcp_servers.ronin.args=["--mcp"]', "-c", f'mcp_servers.ronin.env={{RONIN_SOCK="{d}/s"}}', "-c", 'mcp_servers.ronin.default_tools_approval_mode="approve"', job]
try: r = subprocess.run(a, capture_output=True, text=True, timeout=160, cwd=d, env=e, stdin=subprocess.DEVNULL); said = r.stdout.strip()[-600:] or r.stderr[-600:]
except subprocess.TimeoutExpired: said = "ran out of time"
s = time.time() - t; p.terminate(); p.wait(5); log.seek(0); l = log.read()
if not was: subprocess.run(["osascript", "-e", 'quit app "Calculator"'])
used = [x for x in re.findall(r"tool: (\w+)|^\s*(\w+): [\d.]+ s$", l, re.M)]; print("ok   " if re.search(r"1,?296", said) else "WRONG", f"{who}, {s:.0f} s:", said); print(l[-1500:])
