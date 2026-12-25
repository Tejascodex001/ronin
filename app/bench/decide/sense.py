#!/usr/bin/env python3
"""Whether Ronin's small model does the right quick thing, and leaves everything else to the brain. Nothing is really done: he only says what he would do.
   app/bench/decide/sense.py <test build>/Ronin.app        (needs the small model: Settings, General, "Get it")
   Another one: add  --small <file.gguf or address> [--small-name <model>]  Then only `check` counts, because `tune` is what Ronin himself tries it with."""
import os, subprocess, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__))); import acts
exe = os.path.join(sys.argv[1], 'Contents/MacOS/Ronin'); bad = 0; more = sys.argv[2:]
def name(a): return 'other' if a == 'other' else 'list' if a.endswith('brains') else 'usual' if a.endswith('usual') else a.split('"')[1]
for n in ('check',) if more else ('tune', 'check'):
    want = {t: w for w, l in getattr(acts, n).items() for t in l}
    with tempfile.NamedTemporaryFile('w', suffix='.txt') as f:
        f.write('\n'.join(want)); f.flush(); out = subprocess.run([exe, '--quiet', '--sense', f.name] + more, capture_output=True, text=True, timeout=240).stdout
    for l in out.splitlines():
        if l.startswith('small:'): print(l)
    rows = [l.split('\t') for l in out.splitlines() if l.startswith('sense\t')]; assert len(rows) == len(want), 'the model is not there:\n' + out[:300]
    right = [t for _, t, a, _ in rows if name(a) == want[t] != 'other']; wrong = [(t, want[t], name(a)) for _, t, a, _ in rows if name(a) not in ('other', want[t])]
    left = sum(name(a) == 'other' != want[t] for _, t, a, _ in rows); ms = sorted(int(r[3]) for r in rows)
    print(f'{n}: {len(right)} understood, {left} left to the brain, {len(wrong)} wrong, of {len(want)} sentences. Usually {ms[len(ms) // 2]} ms, the first one {rows[0][3]} ms.')
    for w in wrong: print('   ', w)
    bad += len(wrong)
sys.exit(bad > 0)
