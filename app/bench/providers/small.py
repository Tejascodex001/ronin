#!/usr/bin/env python3
"""Your own quick model: a file or a server that Ronin tries before he uses it. Pretend servers, no real model.
   app/bench/providers/small.py <test build>/Ronin.app"""
import json, os, re, subprocess, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '../decide')); import acts
exe = os.path.join(sys.argv[1], 'Contents/MacOS/Ronin'); want = {t: w for w, l in acts.tune.items() for t in l}; tmp = tempfile.mkdtemp()
class Server:
    """kind: decide | chat | plain (a chat server that doesn't say how sure it is). wrong: sentence -> what it says instead."""
    def __init__(s, kind='decide', models=('m',), key=None, wrong={}, slow=0, sure=.95, away=None):
        s.seen = []; me = s
        class H(BaseHTTPRequestHandler):
            def log_message(*_): pass
            def out(h, code, j, **hd):
                d = json.dumps(j).encode(); h.send_response(code); [h.send_header(k, v) for k, v in hd.items()]; h.send_header('Content-Length', str(len(d))); h.end_headers(); h.wfile.write(d)
            def ok(h):
                me.seen.append((h.path, h.headers.get('Authorization')))
                if away: h.out(307, {}, Location=away + h.path); return False
                if key and h.headers.get('Authorization') != 'Bearer ' + key: h.out(401, {}); return False
                return True
            def do_GET(h):
                if h.ok(): h.out(200, {'data': [{'id': m} for m in models]}) if h.path == '/v1/models' else h.out(404, {})
            def do_POST(h):
                b = json.loads(h.rfile.read(int(h.headers['Content-Length'])))
                if not h.ok(): return
                if b.get('model') not in models: return h.out(404, {})
                time.sleep(slow)
                if h.path == '/v1/systemone' and kind == 'decide':
                    t = b['state']['user said']; c = list(b['questions']['a']['criteria']); assert len(c) <= 26; w = me.say(t, c)
                    return h.out(200, {'answers': {'a': {'type': 'choice', 'choice': w, 'probabilities': {x: sure if x == w else (1 - sure) / len(c) for x in c}}}})
                if h.path == '/v1/chat/completions' and kind != 'decide':
                    m = b['messages'][0]['content']; t = re.search(r'The sentence: "(.*)"', m)[1]; c = [l.split(': ', 1)[1].split(' - ')[0] for l in m.split('\n') if re.match(r'[A-Z]: ', l)]; w = me.say(t, c); j = {'message': {'content': chr(65 + c.index(w))}}
                    if kind == 'chat': j['logprobs'] = {'content': [{'top_logprobs': [{'token': ' ' + chr(65 + c.index(w)), 'logprob': -.02}, {'token': 'The', 'logprob': -5}]}]}
                    return h.out(200, {'choices': [j]})
                h.out(404, {})
        s.say = lambda t, c: 'yes' if 'yes' in c else (lambda w: 'question' if w == 'other' else w)(wrong.get(t) or want.get(t, 'other'))
        s.h = ThreadingHTTPServer(('127.0.0.1', 0), H); threading.Thread(target=s.h.serve_forever, daemon=True).start(); s.url = f'http://127.0.0.1:{s.h.server_port}'
def run(where, *more, key=None, lines=None):
    if lines: f = tempfile.mktemp(dir=tmp); open(f, 'w').write('\n'.join(lines)); more += ('--sense', f)
    e = dict(os.environ); e.pop('RONIN_TEST_KEY', None); e.update({'RONIN_TEST_KEY': key} if key else {})
    return subprocess.run([exe, '--quiet', '--small', where, *more], capture_output=True, text=True, timeout=100, env=e).stdout
tests = []; test = lambda f: tests.append(f) or f
def has(o, *w):
    for x in w: assert x in o, f'no "{x}" in {o[:700]}'
def hasnt(o, *w):
    for x in w: assert x not in o, f'"{x}" in {o[:700]}'
two = ['its too loud', 'write a song about rain']
@test
def decision_server(): o = run(Server().url, lines=two); has(o, 'small: ok', '53 of 54', '| decide 0.84 m', 'its too loud\tlevel("quieter")', 'rain\tother')
@test
def chat_server(): s = Server('chat'); o = run(s.url + '/v1/', lines=two); has(o, 'small: ok', '| chat 0.84 m', 'level("quieter")'); assert '/v1/systemone' in [p for p, _ in s.seen]
@test
def no_sureness(): has(run(Server('plain').url, lines=two), "small: no", "doesn't say how sure", 'its too loud\tother')
@test
def surely_wrong(): o = run(Server(wrong={'its too loud': 'louder'}, sure=.99).url, lines=two); has(o, 'small: no', '99% sure of a wrong answer', 'its too loud\tother')
@test
def a_bit_wrong_raises_the_bar(): o = run(Server(wrong={'its too loud': 'louder'}, sure=.88).url, lines=['make it softer']); has(o, 'small: no', 'only 0 of 54', 'softer\tother')
@test
def list_is_harmless(): has(run(Server(wrong={'get me the third claude': 'list'}).url), 'small: ok', '52 of 54')
@test
def key(): s = Server(key='secret-1'); has(run(s.url, key='secret-1'), 'key: kept', 'small: ok'); has(run(s.url, key='bad'), 'small: no', 'wants a key'); has(run(s.url), 'wants a key')
@test
def several_models(): s = Server(models=('a', 'b')); has(run(s.url), 'There are 2 models', 'Pick one'); has(run(s.url, '--small-name', 'b'), 'small: ok'); has(run(s.url, '--small-name', 'c'), 'small: no', "doesn't have this model")
@test
def sent_elsewhere(): other = Server(); s = Server(away=other.url); has(run(s.url, '--small-name', 'm', key='secret-1'), 'small: no', 'sends me on'); assert not other.seen, 'went to the other server'
@test
def too_slow(): t = time.time(); has(run(Server(slow=1.8).url), 'small: no', 'no quicker'); assert time.time() - t < 45
@test
def nobody_there(): has(run('http://127.0.0.1:9'), 'small: no', 'Nobody answers')
@test
def open_road(): has(run('http://example.com/v1'), 'small: no', 'unprotected'); has(run('ftp://127.0.0.1/x'), 'not an address')
@test
def wrong_file(): p = tmp + '/x.gguf'; open(p, 'w').write('hello'); has(run(p), 'small: no', 'not a GGUF'); has(run(tmp + '/none.gguf'), "can't open that file")
@test
def broken_file(): p = tmp + '/y.gguf'; open(p, 'wb').write(b'GGUF' + b'\1' * 5000); t = time.time(); has(run(p), 'small: no', "can't open this model"); assert time.time() - t < 15, 'took too long to say so'
def one(f):
    try: f(); return f.__name__, None
    except Exception as e: return f.__name__, str(e) or repr(e)
with ThreadPoolExecutor(5) as p: res = list(p.map(one, tests))
for n, e in res: print('ok  ' if not e else 'BAD ', n, e or '')
print(sum(not e for _, e in res), 'of', len(res)); sys.exit(any(e for _, e in res))
