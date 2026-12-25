#!/usr/bin/env python3
"""The phone remote, against the real app with a pretend brain. Nothing leaves this Mac.   app/bench/remote/run.py app/build-x [words of a test]"""
import hashlib, hmac, http.client, json, os, socket, subprocess, sys, tempfile, threading, time, uuid
from concurrent.futures import ThreadPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__)); APP = os.path.join(os.path.abspath(sys.argv[1]), 'Ronin.app/Contents/MacOS/Ronin'); only = sys.argv[2:]; tests = []
def test(n): return lambda f: tests.append((n, f))
def port():
    s = socket.socket(); s.bind(('127.0.0.1', 0)); p = s.getsockname()[1]; s.close(); return p
def soon(f, s=12, what=''):
    t = time.time()
    while time.time() - t < s:
        if (r := f()): return r
        time.sleep(.05)
    raise AssertionError(f'waited {s} s for {what or "it"}')

class Mac:
    "Ronin with the remote switched on, on a port and in a folder of his own."
    def __init__(s, folder=None, ask='always'):
        s.dir = folder or tempfile.mkdtemp(); s.port, f, g = port(), port(), port(); s.log = s.dir + '/brain.log'; open(s.log, 'a').close(); s.said = []
        s.fake = subprocess.Popen([sys.executable, HERE + '/../providers/fake.py', s.log, str(f), str(g)]); time.sleep(.4)
        s.p = subprocess.Popen([APP, '--quiet', '--remote', str(s.port), '--remote-folder', s.dir, '--brain', f'http://127.0.0.1:{f}/v1', '--model', 'script', '--asks', ask], env={**os.environ, 'RONIN_TRIAL': s.dir}, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1)
        threading.Thread(target=lambda: [s.said.append(l.strip()) for l in s.p.stdout], daemon=True).start(); s.heard('READY')
    def heard(s, w): return soon(lambda: next((l for l in reversed(s.said) if l.startswith(w)), None), what=w + ' from ' + str(s.said[-3:]))
    def tell(s, w, back): s.said.clear(); s.p.stdin.write(w + '\n'); s.p.stdin.flush(); return s.heard(back)
    def code(s): return s.tell('code', 'CODE').split()[1]
    def http(s, way, path, body=None, head={}, raw=False):
        c = http.client.HTTPConnection('127.0.0.1', s.port, timeout=8); c.request(way, path, None if body is None else body if isinstance(body, (str, bytes)) else json.dumps(body), head); r = c.getresponse(); d = r.read(); c.close()
        return (r.status, r.headers, d) if raw else (r.status, json.loads(d) if d[:1] == b'{' else d)
    def end(s):
        s.p.kill(); s.fake.kill(); s.p.wait(); s.fake.wait()
class Phone:
    def __init__(s, m, name='Test phone', code=None): s.m = m; st, j = m.http('POST', '/pair', {'code': code or m.code(), 'name': name}); assert st == 200, j; s.key = j['key']; s.now = {}; s.past = None; s.end = None; s.all = []
    @property
    def head(s): return {'Authorization': 'Bearer ' + s.key}
    def do(s, **o): return s.m.http('POST', '/do', {'key': uuid.uuid4().hex, **o}, s.head)
    def listen(s):
        c = http.client.HTTPConnection('127.0.0.1', s.m.port, timeout=40); c.request('GET', '/events', headers=s.head); r = c.getresponse(); assert r.status == 200, r.status; s.c = c; s.r = r; s.end = False
        def go():
            try:
                while (l := r.readline()):
                    if l.strip(): s.now = json.loads(l); s.all.append(s.now); s.past = s.now.get('past', s.past)
            except Exception: pass
            s.end = True
        threading.Thread(target=go, daemon=True).start(); soon(lambda: s.now, what='the first state'); return s
    def say(s, script, about='', words='please'): return s.do(do='say', text=f'{words} SCRIPT ' + json.dumps(script), about=about)
    def reply(s, w, t=15): return soon(lambda: w in s.now.get('now', {}).get('reply', '') and not s.now['busy'], t, f'"{w}", it says {s.now.get("now")}')
    def asked(s, t=15): return soon(lambda: s.now.get('ask'), t, f'a question, it says {s.now}')

@test('a stranger gets nothing')
def _(m):
    for way, path in (('GET', '/events'), ('POST', '/do')):
        for h in ({}, {'Authorization': 'Bearer x.y'}, {'Authorization': 'Basic abc'}, {'Authorization': 'Bearer .'}): st, j = m.http(way, path, {} if way == 'POST' else None, h); assert st == 401, (path, h, st)
    for p in ('/remote.json', '/../remote.json', '/config.json', '/phone.html', '//etc/passwd'): assert m.http('GET', p)[0] == 404, p
    st, h, d = m.http('GET', '/', raw=True); assert st == 200 and b'Connect this phone' in d and m.dir.encode() not in d; rules = h['Content-Security-Policy']; assert "default-src 'none'" in rules and 'unsafe' not in rules and h['X-Frame-Options'] == 'DENY'
    n = rules.split("script-src 'nonce-")[1].split("'")[0]; assert d.count(b'nonce="' + n.encode()) == 2 and b'NONCE' not in d and b'HAS_APP' not in d and n not in m.http('GET', '/', raw=True)[1]['Content-Security-Policy']
@test('the code: only while one is open, once, and gone after seven wrong tries or five minutes')
def _(m):
    assert m.http('POST', '/pair', {'code': '', 'name': 'x'})[0] == 403; c = m.code(); assert len(c) == 12
    nice = c[:4].lower() + '-' + c[4:8] + ' ' + c[8:]; st, j = m.http('POST', '/pair', {'code': nice, 'name': 'A\nB\x07' + 'x' * 90}); assert st == 200 and len(j['key']) == 81, j
    assert m.http('POST', '/pair', {'code': c, 'name': 'again'})[0] == 403
    k = json.load(open(m.dir + '/remote.json')); assert k['devices'][0]['name'] == 'AB' + 'x' * 38, k; assert j['key'].split('.')[1] not in json.dumps(k) and oct(os.stat(m.dir + '/remote.json').st_mode)[-3:] == '600', oct(os.stat(m.dir + '/remote.json').st_mode)
    c = m.code(); r = [m.http('POST', '/pair', {'code': 'WRONG' + str(i), 'name': 'x'})[0] for i in range(7)]; assert r == [403] * 7 and m.http('POST', '/pair', {'code': c, 'name': 'x'})[0] == 403
    c = m.code(); m.tell('late', 'LATE'); assert m.http('POST', '/pair', {'code': c, 'name': 'x'})[0] == 403
@test('the Mac proves who it is before the phone shows its key')
def _(m):
    p = Phone(m); id, secret = p.key.split('.'); n = uuid.uuid4().hex; st, j = m.http('POST', '/hello', {'id': id, 'nonce': n}); print_ = hashlib.sha256(secret.encode()).digest()
    assert st == 200 and j['proof'] == hmac.new(print_, f'{n}|127.0.0.1:{m.port}'.encode(), hashlib.sha256).hexdigest(); assert m.http('POST', '/hello', {'id': 'nobody', 'nonce': n})[0] == 404 and m.http('POST', '/hello', {'id': id, 'nonce': 'short'})[0] == 404
@test('other websites and other names for this address stay out')
def _(m):
    p = Phone(m); b = {'key': uuid.uuid4().hex, 'do': 'stop'}
    assert m.http('POST', '/do', b, {**p.head, 'Origin': 'http://evil.example'})[0] == 403 and m.http('GET', '/', head={'Host': f'evil.example:{m.port}'})[0] == 403 and m.http('POST', '/do', b, {**p.head, 'Origin': f'http://127.0.0.1:{m.port}'})[0] == 200
@test('a job from the phone: the steps, the answer, and the talk so far for the next phone')
def _(m):
    p = Phone(m).listen(); assert p.past == [] and p.now['mac']; open(m.dir + '/a.txt', 'w').close(); st, _ = p.say([['list_folder', {'path': m.dir}], 'All **done**, it is there.']); assert st == 200; p.reply('All **done**')
    n = p.now['now']; assert n['steps'] and n['you'].startswith('please') and 'DeepSeek' in n['by'], n; p.say(['Second answer.']); p.reply('Second answer')
    q = Phone(m, 'Other').listen(); assert [t['reply'] for t in q.past] == ['All **done**, it is there.'] and q.now['now']['reply'] == 'Second answer.', q.past
    assert not any(s['now']['n'] == 2 and 'All **done**' in s['now']['reply'] for s in p.all), 'the old answer stood under the new question'
@test('Yes and No from the phone, and only for the question it shows')
def _(m):
    with tempfile.TemporaryDirectory(prefix='Ronin remote test ', dir=os.path.expanduser('~')) as d:   # he only changes files of your own, so not in the temporary folder
        p = Phone(m).listen(); f = d + '/keep.txt'; g = d + '/go.txt'; [open(x, 'w').close() for x in (f, g)]
        p.say([['move_file', {'from': f, 'to': d + '/f2.txt'}], ['move_file', {'from': g, 'to': d + '/g2.txt'}], 'Finished both.']); a = p.asked(); assert 'keep.txt' in a['title'] and d in a['detail']
        assert p.do(do='yes', about='')[0] == 409 and p.do(do='yes', about=str(uuid.uuid4()))[0] == 409 and p.do(do='say', text='yes', about='')[0] == 409 and p.now['ask']['id'] == a['id']
        assert p.do(do='no', about=a['id'])[0] == 200; b = soon(lambda: (x := p.now.get('ask')) and x['id'] != a['id'] and x, what='the second question'); assert 'go.txt' in b['title'] and p.do(do='yes', about=a['id'])[0] == 409
        assert p.do(do='yes', about=b['id'])[0] == 200; p.reply('Finished both'); assert os.path.exists(f) and not os.path.exists(g) and os.path.exists(d + '/g2.txt') and 'ask' not in p.now
@test('the same message twice is one job')
def _(m):
    p = Phone(m).listen(); k = uuid.uuid4().hex; b = {'key': k, 'do': 'say', 'text': 'please SCRIPT ["Just once."]'}
    assert [m.http('POST', '/do', b, p.head)[0] for _ in range(3)] == [200] * 3; p.reply('Just once'); time.sleep(.5); assert p.now['now']['n'] == 1, p.now
@test('stop')
def _(m):
    p = Phone(m).listen(); p.say([['run_command', {'command': 'sleep 20', 'seconds': 30}], 'Too late.']); a = p.asked(); p.do(do='yes', about=a['id']); soon(lambda: p.now['mood'] == 'working', what='work'); t = time.time(); p.do(do='stop'); soon(lambda: not p.now['busy'], 6, 'the stop'); assert time.time() - t < 5 and 'Too late' not in p.now['now']['reply']
@test('"quit" from the phone does not cut the line for good')
def _(m): p = Phone(m).listen(); p.do(do='say', text='quit'); p.reply('Quit me at the Mac'); assert m.p.poll() is None
@test('a removed phone, one unused for 30 days, and switching it off')
def _(m):
    p = Phone(m).listen(); m.tell('forget', 'FORGOT'); soon(lambda: p.end, 5, 'the line to end'); assert p.do(do='stop')[0] == 401
    q = Phone(m).listen(); m.tell('old', 'OLD'); assert q.do(do='stop')[0] == 401 and json.load(open(m.dir + '/remote.json'))['devices'] == []; soon(lambda: q.end, 5, 'the line to end')
    o = Phone(m).listen(); m.tell('off', 'OFF'); soon(lambda: o.end, 5, 'the line to end')
    try: m.http('GET', '/'); raise SystemError('still open')
    except OSError: pass
    m.tell('on', 'ON'); soon(lambda: not socket.socket().connect_ex(('127.0.0.1', m.port)), 5, 'the door'); o.listen()
@test('after a restart the phone is still known')
def _(m):
    p = Phone(m); m.end(); n = Mac(m.dir)
    try: p.m = n; p.listen(); assert p.do(do='stop')[0] == 200
    finally: n.end()
@test('nonsense, big things and slow starters')
def _(m):
    def raw(b, wait=3):
        s = socket.create_connection(('127.0.0.1', m.port), wait); s.sendall(b); s.settimeout(wait); d = b''
        try:
            while (x := s.recv(4096)): d += x
        except (TimeoutError, ConnectionError): pass
        s.close(); return d
    H = f'Host: 127.0.0.1:{m.port}\r\n'.encode()
    for b in (b'hello\r\n\r\n', b'GET / HTTP/1.1\r\n' + H + b'Content-Length: 5\r\nContent-Length: 6\r\n\r\n', b'POST /do HTTP/1.1\r\n' + H + b'Transfer-Encoding: chunked\r\n\r\n0\r\n\r\n', b'POST /do HTTP/1.1\r\n' + H + b'Content-Length: -1\r\n\r\n', b'POST /do HTTP/1.1\r\n' + H + b'Content-Length: 99999999\r\n\r\n', b'GET / HTTP/1.1\r\nX: ' + b'a' * 9000, b'\xff\xfe\r\n\r\n'): r = raw(b); assert b' 400 ' in r[:20], (b[:40], r[:60])
    p = Phone(m).listen(); assert p.do(do='say', text='x' * 8001)[0] == 400 and p.do(do='say', text='  ')[0] == 400 and p.do(do='dance')[0] == 400 and m.http('POST', '/do', '[]', p.head)[0] == 400
    idle = [socket.create_connection(('127.0.0.1', m.port)) for _ in range(60)]; time.sleep(28); assert p.do(do='stop')[0] == 200, 'slow starters keep the door shut'; [s.close() for s in idle]
@test('one phone keeps few lines, and a sign of life comes')
def _(m):
    p = Phone(m); l = []
    for _ in range(5): q = Phone.__new__(Phone); q.__dict__.update(p.__dict__); q.all = []; q.now = {}; l.append(q.listen())
    soon(lambda: [x.end for x in l] == [True, True, False, False, False] or [x.end for x in l] == [True] * 2 + [False] * 3, 5, 'old lines to go'); c = http.client.HTTPConnection('127.0.0.1', m.port, timeout=20); c.request('GET', '/events', headers=p.head); r = c.getresponse(); r.readline(); t = time.time(); assert r.readline() == b'\n' and time.time() - t < 17
@test('no brain, and Overdrive is shown')
def _(m): p = Phone(m).listen(); m.p.stdin.write('no-brain\n'); m.p.stdin.flush(); time.sleep(.2); p.do(do='say', text='write a poem about rain'); p.reply("don't have a brain"); assert p.now['overdrive'] is False and p.now['locked'] in (True, False)

def one(t):
    s = time.time(); m = Mac()
    try: t[1](m); r = ''
    except BaseException as e: r = f'{type(e).__name__} line {e.__traceback__.tb_next.tb_lineno if e.__traceback__.tb_next else "?"}: {str(e)[:600]}'
    m.end(); print('ok   ' if not r else 'FAIL ', f'{t[0]} ({time.time() - s:.0f}s)', r, flush=True); return not r
l = [t for t in tests if not only or any(w in t[0] for w in only)]; t = time.time()
with ThreadPoolExecutor(5) as x: r = list(x.map(one, l))
print(f'{sum(r)} of {len(r)} good, {time.time() - t:.0f} s'); sys.exit(sum(r) != len(r))
