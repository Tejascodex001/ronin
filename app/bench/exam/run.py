#!/usr/bin/env python3
"""The unseen exam, one try each, on the real screen: run.py <Ronin.app, test build> <exam.jsonl> <folder for the results> [from] [to]
Asks as rarely as the user's own setting (ASKS=serious for more). What he asks all the same is never agreed to: nobody has read the jobs. Prints only numbers and seconds, never the jobs. A job that has a result already is not tried again."""
import json, os, subprocess, sys, time
app, exam, out = sys.argv[1:4]; a, z = int((sys.argv + ['1', '99'][len(sys.argv) - 4:])[4]) if len(sys.argv) > 4 else 1, int(sys.argv[5]) if len(sys.argv) > 5 else 99
os.makedirs(out + '/notes', exist_ok=True)
for l in open(exam):
    x = json.loads(l); n = x['n']; f = f'{out}/{n:02}'
    if not a <= n <= z or os.path.exists(f + '.txt'): continue
    t = time.time(); env = os.environ | {'RONIN_TRAIL': '1', 'RONIN_KNOWHOW': out + '/notes'}
    with open(f + '.part', 'w') as o:
        p = subprocess.Popen([app + '/Contents/MacOS/Ronin', '--headless', '--quiet', '--claude', 'claude2', '--model', 'claude-haiku-5-5', '--asks', os.environ.get('ASKS', 'never'), '--talk', x['say'].replace('|', '/') + '|end'], stdout=o, stderr=subprocess.STDOUT, env=env)
        try: p.wait(240); how = 'ended'
        except subprocess.TimeoutExpired: p.terminate(); p.wait(); how = 'out of time'
    s = time.time() - t; subprocess.run(['screencapture', '-x', '-t', 'jpg', f + '.jpg'])
    open(f + '.part', 'a').write(f'\n== {how} after {s:.1f} s\n'); os.rename(f + '.part', f + '.txt'); print(n, how, f'{s:.0f} s', flush=True)
