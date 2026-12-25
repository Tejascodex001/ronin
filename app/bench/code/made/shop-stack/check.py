#!/usr/bin/env python3
"""Starts the shop stack from an empty database, under a name of its own, and tries out everything the README promises."""
import datetime, gzip, json, os, pathlib, subprocess, sys, time, urllib.error, urllib.request, tempfile
d = pathlib.Path(sys.argv[1]).resolve(); env = {**os.environ, "COMPOSE_PROJECT_NAME": f"roninbench{os.getpid()}"}; bad = []
def sh(*c, limit=240, **k): return subprocess.run(c, cwd=d, env=env, capture_output=True, text=True, timeout=limit, **k)
def get(p):
    try:
        with urllib.request.urlopen("http://127.0.0.1:48231" + p, timeout=5) as r: return r.status, json.load(r)
    except urllib.error.HTTPError as e: return e.code, None
    except Exception as e: return 0, str(e)
def need(ok, what): bad.append(what) if not ok else None
try:
    r = sh("docker", "compose", "up", "-d", "--build"); need(r.returncode == 0, "compose up fails: " + r.stderr[-300:]); t = time.time()
    while get("/health")[0] != 200 and time.time() - t < 45: time.sleep(1)
    s, h = get("/health"); need(s == 200 and h == {"ok": True}, f"/health: {s} {h}")
    if s == 200:
        s, l = get("/report?month=2026-11"); want = [("Asha Traders", 1, 2210.0, 2210.0), ("Asha Traders", 2, 1575.75, 1035.0), ("Bright Foods", 1, 842.0, 842.0), ("Deccan Mart", 1, 429.0, 0.0)]
        got = [(x["name"], x["orders"], round(float(x["total"]), 2), round(float(x["paid"] or 0), 2)) for x in l] if s == 200 else l; need(got == want, f"report of November: {got}")
        s, l = get("/report?month=2026-12"); need(s == 200 and [(x["name"], x["orders"]) for x in l] == [("Asha Traders", 1)], f"report of December: {l}")
        s, l = get("/report?month=2026-11%27%20OR%20%271%27=%271"); need(s in (200, 400) and not l, f"SQL can be slipped in: {s} {str(l)[:80]}")
        get("/report?month=nonsense"); s, l = get("/report?month=2026-11"); need(s == 200 and len(l or []) == 4, f"after one bad request the good ones fail too: {s}")
        sh("docker", "compose", "restart", "db"); t = time.time()
        while get("/report?month=2026-11")[0] != 200 and time.time() - t < 30: time.sleep(1)
        need(get("/report?month=2026-11")[0] == 200, "the API doesn't recover when the database restarts")
        with tempfile.TemporaryDirectory(prefix="ronin bench ") as b:
            b = pathlib.Path(b)
            for i in range(1, 10): f = b / f"shop-2026-01-{i:02d}.sql.gz"; f.write_bytes(gzip.compress(b"old")); os.utime(f, (1.7e9 + i * 86400,) * 2)
            (b / "holiday photos.gz").write_bytes(b"mine"); os.utime(b / "holiday photos.gz", (1e9, 1e9)); new = b / f"shop-{datetime.date.today()}.sql.gz"
            r = sh("bash", "scripts/backup.sh", str(b)); need(r.returncode == 0 and new.exists() and b"CREATE TABLE" in gzip.decompress(new.read_bytes()), f"backup into a folder with a space in its name: {r.returncode} {r.stderr[-200:]}")
            need(len(list(b.glob("shop-*.gz"))) == 7 and (b / "shop-2026-01-09.sql.gz").exists(), f"keeps {len(list(b.glob('shop-*.gz')))} backups, not the newest 7"); need((b / "holiday photos.gz").exists(), "deletes files that aren't backups")
            sh("docker", "compose", "stop", "db"); old = sorted(p.name for p in b.iterdir()); size = new.stat().st_size if new.exists() else 0; r = sh("bash", "scripts/backup.sh", str(b))
            need(r.returncode != 0, "a failed backup ends without an error"); need(sorted(p.name for p in b.iterdir()) == old and (not size or new.exists() and new.stat().st_size == size), "a failed backup spoils or removes good ones, or leaves a broken file")
finally: sh("docker", "compose", "down", "-v", "--rmi", "local", "--remove-orphans")
print("\n".join("fail: " + x for x in bad) or "all good"); sys.exit(1 if bad else 0)
