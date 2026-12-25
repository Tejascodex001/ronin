#!/usr/bin/env python3
"""Tests of test_site against a small shop with known faults, and against page files. No model, no internet.
   app/bench/site/run.py app/build-r"""
import json, os, re, shutil, socket, subprocess, sys, tempfile, time, urllib.request
from concurrent.futures import ThreadPoolExecutor
here = os.path.dirname(os.path.abspath(__file__)); app = os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin'); good = bad = 0
s = socket.socket(); s.bind(('127.0.0.1', 0)); port = s.getsockname()[1]; s.close(); base = f'http://127.0.0.1:{port}'
server = subprocess.Popen([sys.executable, here + '/shop.py', str(port)])
os.makedirs(os.path.expanduser('~/Ronin Bench'), exist_ok=True); box = tempfile.mkdtemp(prefix='site-', dir=os.path.expanduser('~/Ronin Bench'))
def tool(*more, **a):
    t = time.time(); r = subprocess.run([app, '--quiet', '--cut', '30000', *(more or ['--yes']), '--tool', 'test_site', json.dumps(a)], capture_output=True, text=True, timeout=200); return r.stdout + r.stderr, time.time() - t
def yes(what, ok, out=''):
    global good, bad
    if ok: good += 1; print('ok   ', what)
    else: bad += 1; print('FAIL ', what, '\n' + out[-1500:] if bad < 3 else '')
def part(o, a): m = re.search(r'^WRONG  ' + re.escape(a) + r'$[\s\S]*?(?=^WRONG|^A check can)', o, re.M); return m[0] if m else ''
try:
    time.sleep(.6); f = open(box + '/index.html', 'w'); f.write('<title>Front</title><a href=second.html>Second</a><a href=gone.html>Gone</a><p>Hello file'); f.close(); open(box + '/second.html', 'w').write('<title>Two</title><p>I am second')
    shared = '# before each\nopen /list\nclick Clear\nsee Shared list\n' + ''.join(f'# Note {w}\ntype Note = {w}\nclick Add note\nsee {w}\ntype Note = {w}2\nclick Add note\nsee {w}2\nwait 1\nreload\ncount {w} = 1\ncount {w}2 = 1\n' for w in ['red', 'blue', 'green'])
    with ThreadPoolExecutor(2) as p:
        walk = p.submit(tool, url=base); (o, t) = tool(url=base, plan=open(here + '/plan.txt').read()); w, wt = walk.result()
        files = p.submit(tool, url=box + '/index.html'); fp = p.submit(tool, url=box + '/index.html', plan='# To the second page\nclick Second\nat second.html\nsee I am second\n# Straight there\nopen second.html\nsee I am second'); (files, _), (fp, _) = files.result(), fp.result()
    no, _ = tool('--no', url=base, plan='# x\nsee Tiny'); sh, st = tool(url=base, plan=shared); hits = json.load(urllib.request.urlopen(base + '/hits'))
    for x in ['/help', 'error 404', 'linked from', 'scrolls sideways', '[phone size]', "JavaScript error: ReferenceError", 'Not opened, because opening may change something: /logout', 'more of the same kind left out', 'list "Country"']: yes(f'walk: tells "{x}"', x in w, w)
    yes('walk: never opened the link that logs out', '/logout' not in hits); yes('walk: the menu is told once', w.count('link "Offers"') == 1, w); yes(f'walk: under 40 s ({wt:.0f} s)', wt < 40)
    for x in ['Sign up works', 'Sign up works (phone)', 'A mail without @ is refused', 'Empty mail is refused', 'An order goes through, late answer', 'Each check starts with an empty cart']: yes('plan: right: ' + x, x in [y.strip() for y in o.split('\nRight: ')[-1].split('\n')[0].split(';')], o)
    for n, why in [('A mail without @ is refused (phone)', 'Welcome, nobody'), ('The total holds the delivery cost', 'holds "10"'), ("An empty cart can't be ordered", 'Nothing yet'), ("A name that isn't there", 'button "Order"')]: yes('plan: wrong: ' + n, why in part(o, n), o)
    yes('plan: exactly four wrong', '4 wrong' in o and '1 not run' in o and '"make coffee"' in o, o); yes(f'plan: under 40 s ({t:.0f} s)', t < 40, o)
    yes('files: walk and broken link', '"Two"' in files and 'gone.html' in files and 'did not open' in files, files); yes('files: plan', '2 right, 0 wrong' in fp, fp)
    yes('a No runs nothing', 'right' not in no, no); yes(f'checks in each other\'s way are not called wrong ({st:.0f} s)', ' 0 wrong' in sh, sh)
finally: server.kill(); shutil.rmtree(box)
print(f'{good} good, {bad} bad'); sys.exit(bad > 0)
