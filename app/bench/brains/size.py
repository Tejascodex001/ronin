#!/usr/bin/env python3
"""Does the everyday brain see by itself which jobs are long or programming? Stops at the question or after three steps, and refuses everything that needs a Yes, so no job is really done.
   app/bench/brains/size.py <build folder> <jobs.jsonl: asked, answer> [how many of each] [seed] [-- what to add to the command]"""
import json, random, subprocess, sys, threading, time
from concurrent.futures import ThreadPoolExecutor
a = sys.argv[1:]; more = a[a.index('--') + 1:] if '--' in a else ['--claude', 'claude2', '--model', 'claude-haiku-5-5']; a = a[:a.index('--')] if '--' in a else a
app = a[0] + '/Ronin.app/Contents/MacOS/Ronin'; n = int(a[2]) if len(a) > 2 else 8; random.seed(int(a[3]) if len(a) > 3 else 1)
l = [e for r in open(a[1]) for e in (json.loads(r).get('keep') or [json.loads(r)])]; jobs = [e for k in ('quick', 'long', 'code') for e in random.sample([e for e in l if e['answer'] == k], n)]
def go(e):
    t = time.time(); p = subprocess.Popen([app, '--headless', '--quiet', '--asks', 'always', *more, '--ask', e['asked']], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True); w = threading.Timer(45, p.kill); w.start(); got, steps, seen = 'quick', 0, []
    for x in p.stdout:
        seen.append(x.strip()[:80])
        if 'choose: This is a programming' in x: got = 'code'; break
        if 'choose: ' in x: got = 'long'; break
        if ' s in' in x and 'brain:' not in x: steps += 1
        if x.startswith('RONIN') or steps >= 3: break
    p.kill(); w.cancel(); return e, got, round(time.time() - t, 1), steps
with ThreadPoolExecutor(3) as x: r = list(x.map(go, jobs))
for e, got, s, k in r:
    if got != e['answer']: print(f"{e['answer']:5} -> {got:5} {s:5} s, {k} steps | {e['asked'][:150]}")
for k in ('quick', 'long', 'code'): v = [x for x in r if x[0]['answer'] == k]; print(k, sum(x[1] == k for x in v), 'of', len(v), '| handed over at all', sum(x[1] != 'quick' for x in v))
