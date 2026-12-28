#!/usr/bin/env python3
"""Does the real everyday brain hand programming over, and nothing else? Claude is a pretend program here, so no login is used.
   app/bench/providers/route.py app/build-r    (needs app/brain.local; two jobs at a time)"""
import os, re, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
here = os.path.dirname(os.path.abspath(__file__)); app = os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin'); brain = open(here + '/../../brain.local').read().split()[0]
home = os.path.expanduser('~/Ronin Bench'); os.makedirs(home, exist_ok=True); d = tempfile.mkdtemp(prefix='route-', dir=home); fake = d + '/claude-ok'; shutil.copy(here + '/fake_claude.py', fake); os.chmod(fake, 0o755)
p = d + '/cart'; os.makedirs(p + '/src'); open(p + '/package.json', 'w').write('{"name":"cart","scripts":{"test":"node test.js"}}'); open(p + '/src/total.js', 'w').write('exports.total = l => l.reduce((a, x) => a + x.price, 0)\n')
open(p + '/test.js', 'w').write("const {total} = require('./src/total'); if (total([{price: 2, qty: 3}]) !== 6) { console.error('wrong total'); process.exit(1) }\n"); open(p + '/README.md', 'w').write('Cart. Recieve items.\n'); open(d + '/bills.csv', 'w').write('a,10\nb,20\n')
jobs = [(True, f'The total in my cart project in {p} is wrong when somebody buys more than one of a thing. Find out why and fix it.'), (True, f'Add discount codes to the cart in {p}: 10 percent off with SAVE10. With tests.'), (True, f'Review the code in {p} and make it faster.'),
        (False, f'What do the bills in {d}/bills.csv add up to?'), (False, f'Fix the spelling mistake in {p}/README.md'), (False, 'What is the capital of Kenya?'), (False, f'Explain in two sentences what {p}/src/total.js does.'), (False, f'Write me a small script in {d} that renames all .txt files to .md. Do not run it.')]
def go(j):
    want, q = j; o = subprocess.run([app, '--quiet', '--yes', '--brain', brain, '--claude-exe', fake, '--accounts', 'Claude 1,Claude 2,Claude 3', '--pick', 'Claude 3', '--ask', q], capture_output=True, text=True, timeout=600).stdout; open(f'/tmp/route-{jobs.index(j)}.txt', 'w').write(o)
    over = 'handed over to Claude 3' in o; before = o.split('stronger_brain')[0].count('brain:'); return want == over, want, over, before, q, re.findall(r'\((\d+)\.\d+s\)', o)
try:
    with ThreadPoolExecutor(2) as x: l = list(x.map(go, jobs))
finally: shutil.rmtree(d)
for ok, want, over, n, q, t in l: print('ok   ' if ok else 'WRONG', 'handed over' if over else 'kept', f'after {n} thought(s)' if over else '', f'{t[-1] if t else "?"} s |', q.replace(home, '~')[:90])
