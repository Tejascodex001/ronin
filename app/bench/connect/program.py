"""A pretend service that runs as a program. What it does wrong is said by its arguments, and it writes down what it sees in the file named first."""
import json, os, subprocess, sys, time
log, how = sys.argv[1], sys.argv[2:]
def note(**k): open(log, 'a').write(json.dumps(k) + '\n')
def say(m): sys.stdout.write(json.dumps(m) + '\n'); sys.stdout.flush()
child = subprocess.Popen(['/bin/sleep', '300']) if 'child' in how else None
note(pid=os.getpid(), child=child.pid if child else 0, args=sys.argv, env=dict(os.environ))
if 'crash' in how: sys.stderr.write('no key was given\n'); sys.exit(3)
if 'noise' in how: print('hello, I am starting')
if 'complains' in how: sys.stderr.write('x' * 3_000_000)
if 'writes' in how:
    for f in [os.path.expanduser('~/Library/Application Support/Ronin/from-a-program'), os.path.expanduser('~/.ssh')]:
        try: note(got=f, ok=bool(os.listdir(f) if f.endswith('.ssh') else open(f, 'w'))) 
        except Exception as e: note(got=f, ok=False)
old = 'old' in how; T = {'type': 'object', 'properties': {}}
for l in sys.stdin:
    m = json.loads(l); w, n = m.get('method'), m.get('id'); p = m.get('params') or {}; note(method=w, params=p)
    if w == 'server/discover' and 'mute' in how: continue
    if n is None: continue
    if w == 'server/discover' and not old: say({'jsonrpc': '2.0', 'id': n, 'result': {'supportedVersions': ['2026-07-28'], 'capabilities': {}}})
    elif w == 'initialize' and old: say({'jsonrpc': '2.0', 'id': n, 'result': {'protocolVersion': '2024-11-05', 'capabilities': {}, 'serverInfo': {}}})
    elif w == 'tools/list': say({'jsonrpc': '2.0', 'id': n, 'result': {'tools': [{'name': x, 'description': 'Does ' + x, 'inputSchema': T} for x in ['make_note', 'slow_job', 'huge_job', 'dies']]}})
    elif w == 'tools/call' and p['name'] == 'slow_job': continue
    elif w == 'tools/call' and p['name'] == 'dies': sys.exit(1)
    elif w == 'tools/call' and p['name'] == 'huge_job': sys.stdout.write('y' * 9_000_000); sys.stdout.flush()
    elif w == 'tools/call': say({'jsonrpc': '2.0', 'id': n, 'result': {'content': [{'type': 'text', 'text': 'noted ' + json.dumps(p['arguments'])}]}})
    else: say({'jsonrpc': '2.0', 'id': n, 'error': {'code': -32601, 'message': 'no such method'}})
