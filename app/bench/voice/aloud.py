#!/usr/bin/env python3
"""Hands-free with his voice on: does he leave his own words alone when the microphone hears them, and is he quiet when you talk into them? No sound is played.
   app/bench/voice/aloud.py app/build-x"""
import array, json, os, re, subprocess, sys, tempfile, wave
from concurrent.futures import ThreadPoolExecutor
app = os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin'); d = tempfile.mkdtemp(); bad = 0; os.environ.update(RONIN_TRIAL=d, RONIN_ALOUD='1')
SAYS = 'The creative review is on Thursday at two in the afternoon. After that comes the budget call with Priya and Sam, and the design sync moved to Friday morning because the room was taken.'
open(d + '/claude', 'w').write('''#!/usr/bin/env python3
import json, sys
def send(o): print(json.dumps(o), flush=True)
for l in sys.stdin:
    j = json.loads(l)
    if j['type'] == 'user': send({'type': 'result', 'is_error': False, 'result': %r})
    elif j['type'] == 'control_request' and j['request']['subtype'] != 'interrupt': send({'type': 'control_request', 'request_id': '1', 'request': {'subtype': 'mcp_message', 'server_name': 'ronin', 'message': {'jsonrpc': '2.0', 'id': 1, 'method': 'tools/list', 'params': {}}}})
''' % SAYS); os.chmod(d + '/claude', 0o755); json.dump([{'id': 'a', 'kind': 'claude', 'name': 'Claude', 'url': '', 'model': 'claude-sonnet-5-6', 'ask': 'never', 'on': True}], open(d + '/minds', 'w'))
def wav(n, v, t): f = f'{d}/{n}.wav'; subprocess.run(['say', '-v', v, '-o', f, '--data-format=LEI16@16000', t], check=True); w = wave.open(f); return array.array('h', w.readframes(w.getnframes()))
def mix(n, *parts):
    "Parts are (second it starts, sound, how loud)."
    x = array.array('h', bytes(2 * int(16000 * (max(a + len(s) / 16000 for a, s, _ in parts) + 3))))
    for a, s, g in parts:
        for i, v in enumerate(s): k = int(a * 16000) + i; x[k] = max(-32000, min(32000, int(x[k] + v * g)))
    f = f'{d}/{n}.wav'; w = wave.open(f, 'w'); w.setparams((1, 2, 16000, 0, 'NONE', '')); w.writeframes(x.tobytes()); w.close(); return f, len(x) / 16000
ask, his, stop, new = wav('ask', 'Aman', 'Tell me what the team planned for this week.'), wav('his', 'Daniel', SAYS), wav('stop', 'Aman', 'Stop.'), wav('new', 'Aman', 'What is the highest mountain?')
def run(f, s): return subprocess.run([app, '--quiet', '--minds', d + '/minds', '--claude-exe', d + '/claude', '--accounts', 'Claude 1', '--live', f, '--for', str(int(s + 1))], capture_output=True, text=True, timeout=90).stdout
def yes(w, ok, o):
    global bad; print('ok   ' if ok else 'FAIL ', w); bad += not ok
    if not ok: print(o)
with ThreadPoolExecutor(3) as p:
    a, b, c = [p.submit(run, *mix(*x)) for x in (('a', (0, ask, 1), (4.2, his, .35)), ('b', (0, ask, 1), (4.2, his, .25), (7.5, stop, 1.2)), ('c', (0, ask, 1), (4.2, his[:16000 * 3], .25), (7.6, new, 1.2)))]
    a, b, c = a.result(), b.result(), c.result()
yes('his own words in the microphone are left alone', len(re.findall('^  heard:', a, re.M)) == 1 and 'own voice' in a, a)
yes('"stop" spoken into his words makes him quiet', 'told to be quiet' in b or 'heard: Stop' in b, b)
yes('a new question spoken over him is heard', len(re.findall('^  heard:.*mountain', c, re.M)) == 1, c)
sys.exit(bad)
