#!/usr/bin/env python3
"""Does he hear whole sentences when somebody talks with pauses, and does a pause not throw a job away? Spoken by the Mac's own voice, answered by a pretend Claude. No internet.
   app/bench/hearing.py app/build-x"""
import json, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
app = os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin'); d = tempfile.mkdtemp(); good = bad = 0; os.environ['RONIN_TRIAL'] = d
SLOW = '''#!/usr/bin/env python3
import json, sys, threading
def send(o): print(json.dumps(o), flush=True)
cut = threading.Event()
def answer(c):
    cut.clear(); stopped = cut.wait(6); send({'type': 'result', 'is_error': False, 'result': '' if stopped else 'GOT: ' + c.split('[New message]')[-1].split(']\\n')[-1].strip()})
for l in sys.stdin:
    j = json.loads(l)
    if j['type'] == 'user': threading.Thread(target=answer, args=(j['message']['content'],)).start()
    elif j['type'] == 'control_request' and j['request']['subtype'] == 'interrupt': cut.set()
    elif j['type'] == 'control_request': send({'type': 'control_request', 'request_id': '1', 'request': {'subtype': 'mcp_message', 'server_name': 'ronin', 'message': {'jsonrpc': '2.0', 'id': 1, 'method': 'tools/list', 'params': {}}}})
'''
open(d + '/claude', 'w').write(SLOW); os.chmod(d + '/claude', 0o755); json.dump([{'id': 'a', 'kind': 'claude', 'name': 'Claude', 'url': '', 'model': 'claude-sonnet-5-6', 'ask': 'never', 'on': True}], open(d + '/minds', 'w'))
def yes(what, ok, out=''):
    global good, bad
    if ok: good += 1; print('ok   ', what)
    else: bad += 1; print('FAIL ', what, '\n' + out[-1500:])
def talk(n, *parts):
    "Sentences and the pauses in between, in seconds."
    t = ' '.join(p if isinstance(p, str) else f'[[slnc {int(p * 1000)}]]' for p in parts) + ' [[slnc 2500]]'; f = f'{d}/{n}.aiff'; subprocess.run(['say', '-v', 'Aman', '-o', f, t], check=True)
    s = float(re.search(r'duration: ([\d.]+)', subprocess.run(['afinfo', f], capture_output=True, text=True).stdout)[1])
    return subprocess.run([app, '--quiet', '--minds', d + '/minds', '--claude-exe', d + '/claude', '--accounts', 'Claude 1,Claude 2', '--live', f, '--for', str(int(s + 2))], capture_output=True, text=True, timeout=90).stdout
def heard(o): return [re.sub(r'[^a-z ]', '', x.lower()).strip() for x in re.findall(r'^  heard: (.*)', o, re.M)]
with ThreadPoolExecutor(3) as p:
    a = p.submit(talk, 'a', 'Hello, can you hear me?', 1.8, 'So what are your capabilities?', 1.6, 'I told you to type that into the chat bar.', 1.7, 'Can you change the model to Claude 2?', 1.6, 'What is the highest mountain?', 8)
    b = p.submit(talk, 'b', 'Tell me about the biggest planet.', 3, 'Can you hear me?', 1.6, 'Hmm.', 6)
    c = p.submit(talk, 'c', 'What is the capital of Kenya?', 3, 'Okay, can you stop.', 3)
    a, b, c = a.result(), b.result(), c.result()
yes('every sentence is heard whole, nothing sticks to the next one', [re.sub(' to$', '', x) for x in heard(a)] == ['hello can you hear me', 'so what are your capabilities', 'i told you to type that into the chat bar', 'can you change the model to claude', 'what is the highest mountain'], a)
yes('switched by voice, and the next question goes there', 'RONIN (Claude 2' in a and 'highest mountain' in a.split('GOT:')[-1], a)
yes('"can you hear me" and "hmm" don\'t end what he is doing', 'GOT: Tell me about the biggest planet' in b, b)
yes('"okay, can you stop" stops', 'GOT' not in c, c)
def say(*q):
    a = [app, '--quiet'];
    for x in q: a += ['--ask', x]
    return subprocess.run(a, capture_output=True, text=True, timeout=60).stdout
def hear(q): return subprocess.run([app, '--quiet', '--heard', q], capture_output=True, text=True).stdout.strip()
o = say('Hello.', 'you hear me?', 'Hey Ronan, am I audible?', ".. So I'm a loud and clear."); yes('greetings are answered at once', o.count('Yes, I hear you.') == 3 and 'What can I do?' in o, o)
for q, w in {'or, can you change the model to Claude?': 'TO Claude 1/Claude 2/Claude 3', ', can, can you change the clot model to plot two?': 'TO Claude 2', '.. No, I mean, the default model which you are using is Claude one for Ronin. I wanted to change to Claude 2.': 'TO Claude 2', 'change Claude 1 to Claude 2': 'TO Claude 2', 'use Claude 2 always': 'TO Claude 2', 'Can you change the model to Claude to?': 'TO Claude 2', 'switch to Claude to fix the tests': 'TO Claude 1/Claude 2/Claude 3 | fix the tests', 'change the default model to Claude 3': 'TO Claude 3',
             'change the color to blue': 'NOTHING', 'can you plot two graphs': 'NOTHING', 'use the plot two data': 'NOTHING', 'I want to go to the cloud console': 'NOTHING', 'change the title to Claude 2 is great': 'NOTHING', 'The model is broken. Fix it.': 'NOTHING'}.items(): r = hear(q); yes(f'{w}: {q}', r == w, r)
print(f'{good} good, {bad} bad'); sys.exit(bad > 0)
