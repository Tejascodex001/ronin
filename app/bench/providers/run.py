#!/usr/bin/env python3
"""Tests of the brains against a pretend server and pretend programs. Uses no real login, key or model.
   app/bench/providers/run.py app/build-p            (add words to run only the tests with them in the name)
   app/bench/providers/run.py app/build-p 1/3        runs a third of them, so three of these side by side finish sooner"""
import json, os, re, shutil, socket, subprocess, sys, tempfile, time

here = os.path.dirname(os.path.abspath(__file__)); app = os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin'); only = [x for x in sys.argv[2:] if not re.fullmatch(r'\d+/\d+', x)]; part, parts = next((map(int, x.split('/')) for x in sys.argv[2:] if x not in only), (1, 1)); count = 0
tmp = os.path.realpath(tempfile.mkdtemp(prefix='ronin-brains-')); box = os.path.join(tmp, 'box'); os.mkdir(box); open(box + '/hello.txt', 'w').write('hi'); log = tmp + '/log'
def free(): s = socket.socket(); s.bind(('127.0.0.1', 0)); p = s.getsockname()[1]; s.close(); return p
port, other, dead = free(), free(), free(); server = subprocess.Popen([sys.executable, here + '/fake.py', log, str(port), str(other)]); base = f'http://127.0.0.1:{port}'
for _ in range(50):
    try: socket.create_connection(('127.0.0.1', port), .2).close(); break
    except OSError: time.sleep(.1)
KEY = 'made-up-key-abcdef'; good = bad = 0; job = f'What is in {box} ?'

def mind(model='good', url=None, **k): return {'id': k.pop('id', model), 'kind': 'server', 'name': 'Fake', 'url': url or base + '/v1', 'model': model, 'ask': 'never', **k}
def ronin(minds, *ask, keys=None, more=(), env={}):
    open(log, 'w').close(); f = tmp + '/minds.json'; json.dump(minds, open(f, 'w')); k = tmp + '/keys.json'; json.dump(keys or {}, open(k, 'w'))
    a = [app, '--quiet', '--yes', '--minds', f, '--keys', k, *more]
    for x in ask: a += ['--ask', x]
    t = time.time(); r = subprocess.run(a, capture_output=True, text=True, timeout=90, env={**os.environ, **env}); global took, sent; took = time.time() - t; sent = [json.loads(l) for l in open(log)]
    assert KEY not in r.stdout + r.stderr, 'the key was printed'; return r.stdout + r.stderr
def posts(): return [x['body'] for x in sent if x['body']]
def test(name):
    def go(f):
        global good, bad, count
        if only and not any(w in name for w in only): return
        count += 1
        if count % parts != part % parts: return
        try: f(); good += 1; print('ok   ', name)
        except Exception as e: bad += 1; print('FAIL ', name, '|', type(e).__name__, str(e) if len(str(e)) < 2400 else str(e)[:700] + '\n ... \n' + str(e)[-1600:])
    return go
def has(out, *w):
    for x in w: assert x in out, f'no "{x}" in: {out[-900:]}'
def hasnt(out, *w):
    for x in w: assert x not in out, f'"{x}" in: {out[-900:]}'
found = 'Finished: '

@test('a tool-using job')
def _():
    o = ronin([mind()], job); has(o, 'step:', 'hello.txt', found, 'RONIN (Fake)'); b = posts()[0]
    assert b['max_tokens'] == 16000 and b['reasoning_effort'] == 'low' and b['temperature'] == 0.4
@test('nothing to think with')
def _(): has(ronin([], job), "I don't have a brain to think with yet")
@test('first is off, second answers within the knock')
def _(): o = ronin([mind(id='a', url=f'http://127.0.0.1:{dead}/v1', name='Gone'), mind(id='b', name='Second')], job); has(o, 'RONIN (Second)', found); assert took < 6, took
@test('three brains, only the last works')
def _(): has(ronin([mind('m500', name='A'), mind('m429', name='B'), mind(name='C')], job), 'RONIN (C)', found)
@test('none can be reached')
def _(): has(ronin([mind(url=f'http://127.0.0.1:{dead}/v1', name='Gone')], 'who are you'), "I can't reach Gone right now."); assert took < 8, took
@test('a wrong key: plain words, no key, next one takes over')
def _():
    o = ronin([mind('m401', locked=True, name='Paid')], 'who are you', keys={'m401': KEY}); has(o, "Paid didn't accept the key"); hasnt(o, 'Incorrect')
    has(ronin([mind('m401', locked=True, name='Paid'), mind(name='Next')], job, keys={'m401': KEY}), 'RONIN (Next)')
@test('the right key goes along, and is in no dump')
def _():
    d = tmp + '/dump'; os.mkdir(d); o = ronin([mind(url=base + '/locked/v1', locked=True)], job, keys={'good': KEY}, env={'RONIN_DUMP': d}); has(o, found); assert all(x['key'] == 'Bearer ' + KEY for x in sent)
    assert os.listdir(d) and not any(KEY in open(f'{d}/{f}').read() for f in os.listdir(d))
@test('a missing key')
def _(): has(ronin([mind(locked=True)], 'who are you'), 'The key for Fake is missing'); assert not sent
@test('no key over plain http to a stranger')
def _():
    for u in ('http://example.com/v1', 'http://10.0.0.1.example.com/v1', 'http://100.128.0.1/v1', 'http://myserver/v1'): has(ronin([mind(url=u, locked=True)], 'who are you', keys={'good': KEY}), 'I only send a key over https')
@test('a redirect is not followed')
def _():
    o = ronin([mind(url=base + '/redirect/v1', locked=True, name='Hop')], 'who are you', keys={'good': KEY}); has(o, 'Hop sent me on to another address'); assert all(x['port'] == port for x in sent), 'it went to the other server'
@test('a broken line or a server that stumbles in the middle of a job')
def _(): o = ronin([mind('stumble', name='One')], job, env={'RONIN_HASTE': '.05'}); has(o, 'RONIN (One)', found, 'hello.txt'); assert o.count('step:') == 1, o; assert sum(b.get('stream', False) for b in posts()) == 5, len(posts())
@test('the very first question arrives only in part')
def _(): has(ronin([mind('early', name='One')], job, env={'RONIN_HASTE': '.05'}), 'RONIN (One)', found); assert sum(b.get('stream', False) for b in posts()) == 3, len(posts())
@test('a bad line at the very first question: patient when alone, else the next one takes it')
def _():
    has(ronin([mind('first', name='One')], job, env={'RONIN_HASTE': '.05'}), 'RONIN (One)', found, 'The line to One is bad'); has(ronin([mind('first', name='One'), mind(name='Two')], job, env={'RONIN_HASTE': '.05'}), 'RONIN (Two)', found)
@test('the line dies in the middle of an answer')
def _(): has(ronin([mind('breaks', name='One')], job), 'The first half, and the second half.')
@test('lost halfway: nothing is done twice')
def _(): o = ronin([mind('dies', name='One'), mind(name='Two')], job, env={'RONIN_HASTE': '.02'}); has(o, 'I lost One halfway', 'continue with Two'); assert all(b['model'] == 'dies' for b in posts())
@test('busy in the middle: it waits and goes on')
def _(): has(ronin([mind('busy')], job), found)
def play(*l, **k): o = ronin([mind('script')], 'SCRIPT ' + json.dumps([['run_command', {'command': f'echo {i}'}] for i in range(3)] + list(l)), **k); return re.search(r'RONIN \(Fake\): ([\s\S]*?)\n  \(', o)[1].strip(), o
@test('the brain goes away during the last look: the finished answer is still given')
def _():
    fast = {'env': {'RONIN_HASTE': '0.02'}}
    for how in ('DIE', 'ERR'):
        a, o = play('All three are done.', how, **fast); has(a, 'All three are done.', "couldn't double-check"); assert a.count('All three') == 1, a
        a, o = play('All three are done.', ['run_command', {'command': 'echo again'}], how, **fast); has(a, 'All three are done.'); assert 'please check it' in a or "couldn't double-check" in a, a
        a, o = play(how, **fast); hasnt(a, 'double-check')
@test('thinking without end is cut short, and many steps for a short request get a word')
def _():
    t = time.time(); a, o = play('THINK', env={'RONIN_HASTE': '.04'}); has(a, 'Decided.'); assert time.time() - t < 12, o
    # Once may be a hard question: only that step goes without.
    a, o = play(['THINK', ['list_folder', {'path': box}]], 'Seen.', env={'RONIN_HASTE': '.04'}); has(a, 'Seen.'); e = [p.get('reasoning_effort') for p in posts() if p.get('stream')]; assert e == ['low'] * 4 + ['none'] + ['low'] * 2, e
    # Twice, and the next three steps go without as well. Then he may think again.
    a, o = play(*[['THINK', ['run_command', {'command': f'echo {i}'}]] for i in 'ab'], *[['run_command', {'command': f'echo {i}'}] for i in 'cde'], 'Seen.', env={'RONIN_HASTE': '.04'}); has(a, 'Seen.'); e = [p.get('reasoning_effort') for p in posts() if p.get('stream')]; assert e == ['low'] * 4 + ['none', 'low'] + ['none'] * 4 + ['low'] * 2, e   # the second loss, then three
    # Counted in words, so the pretend orders are written without spaces.
    o = ronin([mind('script')], 'SCRIPT ' + json.dumps([['run_command', {'command': f'date;pwd;:{i}'}] for i in range(9)] + ['Done.'], separators=(',', ':'))); has(o, 'many steps: told to finish or ask', 'Done.')
    a, o = play('Short.'); hasnt(o, 'many steps')
@test('his last look: the real answer is given, not the OK')
def _():
    a, o = play('It is 42.', 'OK'); assert a == 'It is 42.', o; a, o = play('It is 42.', ['run_command', {'command': 'echo 42'}], 'OK'); assert a == 'It is 42.', o; assert o.count('Checking that') == 1, o
    a, o = play('It is 42.', ['run_command', {'command': 'echo 43'}], 'It is 43.'); assert a == 'It is 43.', o; a, o = play('It is 42.', 'It is 43.'); assert a == 'It is 43.', o
    a, o = play('It is 42.', ['write_file', {'path': box + '/sum.txt', 'text': '43'}], 'OK', 'It is 43 now.'); assert a == 'It is 43 now.', o
    a, o = play('It is 42.', ['run_command', {'command': 'echo 42'}], ''); assert a == "It is 42.\nI couldn't double-check this one.", o
@test('"Fixed" without having changed anything is not believed')
def _():
    home = os.path.expanduser('~/Ronin Bench'); os.makedirs(home, exist_ok=True); d = tempfile.mkdtemp(prefix='claims-', dir=home); f = d + '/typo.txt'; ask = lambda q, *l: ronin([mind('script')], q + ' SCRIPT ' + json.dumps(list(l))); doubt = 'nothing was changed'
    open(f, 'w').write('helo\n'); o = ask(f'Fix the typo in {f}', 'Fixed the typo.', ['edit_file', {'path': f, 'old': 'helo', 'new': 'hello'}], 'It says hello now.'); assert open(f).read() == 'hello\n', o; has(o, doubt, 'It says hello now.'); assert 'Fixed the typo.' not in o.split('RONIN (')[1], o
    open(f, 'w').write('helo\n'); o = ask(f'Fix the typo in {f}', ['read_file', {'path': f}], 'Fixed the typo.', 'I could not change it.'); has(o, doubt, 'I could not change it.')
    o = ask(f'Fix the typo in {f}', ['edit_file', {'path': f, 'old': 'not there', 'new': 'hello'}], 'Fixed the typo.', 'I could not change it.'); has(o, doubt, 'I could not change it.')
    o = ask(f'Fix the typo in {f}', ['edit_file', {'path': f, 'old': 'helo', 'new': 'hello'}], 'Fixed the typo.'); assert doubt not in o, o
    for q, x in [('Why was the bridge moved?', 'It was moved because of the river.'), (f'Fix the typo in {f}', 'There is no typo in it, so I left it as it is.'), ('Write a short poem about rain', 'I made this: rain, rain.')]: o = ask(q, x); assert doubt not in o, o; has(o, x)
    shutil.rmtree(d)
def heard(*l):
    a = [app, '--quiet']; [a.extend(['--heard', x]) for x in l]; return [x for x in subprocess.run(a, capture_output=True, text=True, timeout=60).stdout.split('\n') if re.match('TO|ANY|BACK|CODING|LONG|NOTHING', x)]
@test('switching brains: what counts as a wish to switch, and what does not')
def _():
    c = 'Claude 1/Claude 2/Claude 3'
    want = {'switch to Claude 2': 'TO Claude 2', 'Switch the model to Claude three.': 'TO Claude 3', 'ok ronin, switch to clause 3 please': 'TO Claude 3', 'switch to cloud two': 'TO Claude 2', 'switch to deep seek': 'TO DeepSeek', 'go back to DeepSeek': 'TO DeepSeek', 'use deep sick': 'TO DeepSeek', 'switch to Dipsik': 'TO DeepSeek', 'Can, you switch to Deep Seek?': 'TO DeepSeek', 'Can you change the model to deep sickk?': 'TO DeepSeek', 'to... Hey, I told you to switch to Deep Seek model, right?': 'TO DeepSeek',
        'switch model to something else': 'ANY', 'switch model': 'ANY', 'change the model please': 'ANY', 'switch to another model': 'ANY', 'can you switch the brain?': 'ANY', 'switch to Claude': 'TO ' + c, 'use opus': 'TO ' + c + ' claude-opus-5-6', 'switch to Claude Sonnet 5.6': 'TO ' + c + ' claude-sonnet-5-6', 'switch back': 'BACK',
        'use Claude 2 to fix the login bug': 'TO Claude 2 ONCE | fix the login bug', 'Switch to Claude 1 and fix the tests in ~/x': 'TO Claude 1 | fix the tests in ~/x', 'fix the tests in ~/x, use Claude 2': 'TO Claude 2 ONCE | fix the tests in ~/x', 'read my mail using deepseek for this': 'TO DeepSeek ONCE | read my mail', 'ask Claude 3 to review my code': 'TO Claude 3 ONCE | to review my code',
        'use Claude 3 for coding': 'CODING Claude 3', 'use deepseek for all coding jobs from now on': 'CODING DeepSeek', 'use Claude 2 for long jobs': 'LONG Claude 2', 'use DeepSeek for hard tasks from now on': 'LONG DeepSeek',
        **{x: 'NOTHING' for x in ['compare Claude and DeepSeek', 'write a bot using Claude', 'use the DeepSeek API in my app', 'switch to Chrome', 'switch to the cloud tab', 'use Claude API to build a chat', 'switch the model to opus in config.json', 'open Claude', 'what is Claude 2?', 'how do I switch the model in Cursor', 'integrate my app with Claude', 'use cloud storage for the backup', 'switch off the lights', 'change the model of the car in my essay', 'go to claude.ai', 'which model are you?', 'did Claude finish?', 'ask Claude code for the status of the thread', 'use Claude in T3 to fix it']}}
    o = subprocess.run([app, '--quiet', '--heard', 'Use Claude 2 for this: run\n  def f():\n    return  1', '--heard', 'run\n  def f():\n    return  1\nuse DeepSeek for this'], capture_output=True, text=True, timeout=60).stdout; assert o.count('run\n  def f():\n    return  1') == 2, o
    got = heard(*want); assert len(got) == len(want), got; bad = [(q, w, g) for (q, w), g in zip(want.items(), got) if w != g]; assert not bad, '\n'.join(map(str, bad))
def two(*ask, mode='ok', picks=(), more=(), first='script', url=None, order=1, **k):
    p = f'{tmp}/claude-{mode}'; shutil.copy(here + '/fake_claude.py', p); os.chmod(p, 0o755); m = [mind(first, name='DeepSeek', url=url)] + [{'id': 'claude', 'kind': 'claude', 'name': 'Claude', 'account': 'Claude 1', 'model': 'claude-sonnet-5-6', 'ask': 'never'}][::order]
    return ronin(m, *ask, more=['--claude-exe', p, '--accounts', 'Claude 1,Claude 2,Claude 3', *[x for y in picks for x in ('--pick', y)], *more], **k)
hand = 'Fix the bug SCRIPT ' + json.dumps([['stronger_brain', {'kind': 'code', 'found': 'it is in a.py'}], 'I did it myself.'])
@test('programming goes to the Claude you pick, and you are asked once')
def _():
    o = two(hand, 'Fix the next bug SCRIPT ' + json.dumps([['stronger_brain', {'kind': 'code'}], 'I did it myself.']), picks=['Claude 3']); has(o, 'This is a programming job. I recommend Claude 1. Shall I use it?', 'Stay with DeepSeek', 'handed over to Claude 3', 'claude-opus-5-6 high', 'it is in a.py'); assert o.count('I recommend') == 1 and o.count('handed over to Claude 3') == 2 and 'RONIN (DeepSeek)' not in o, o
@test('a long job: a stronger brain is recommended, you are asked once, and the answer is kept')
def _():
    long = 'Go through all my notes and write a report SCRIPT ' + json.dumps([['stronger_brain', {'kind': 'long', 'found': 'there are 80 notes'}], 'I did it myself.'])
    o = two(long, long, picks=['yes']); has(o, 'This is a long job. I recommend Claude 1. Shall I use it?', 'handed over to Claude 1', 'claude-opus-5-6', 'because it is a long job', 'there are 80 notes'); assert o.count('I recommend') == 1 and o.count('handed over') == 2, o
    o = two(long, long, picks=['no']); has(o, 'RONIN (DeepSeek): I did it myself.'); assert o.count('I recommend') == 1 and 'handed over' not in o, o
    o = two(long, more=['--long', 'claude:Claude 3']); has(o, 'handed over to Claude 3'); assert 'I recommend' not in o, o
    o = two(long, more=['--long', 'same']); assert 'I recommend' not in o and 'handed over' not in o, o
    # Your own word about the brain comes first, and closing the question settles nothing.
    o = two('use DeepSeek for this: ' + long); assert 'I recommend' not in o and 'handed over' not in o, o
    o = two(long, long); assert o.count('I recommend') == 1 and 'handed over' not in o, o
@test('the tool for a stronger brain is there only when there is one')
def _():
    names = lambda: [[t['function']['name'] for t in b.get('tools', [])] for b in posts()]
    two('say hi SCRIPT ["Hi."]'); assert all('stronger_brain' in n for n in names() if n), names(); ronin([mind('script', name='One')], 'say hi SCRIPT ["Hi."]', more=['--coding', 'same', '--long', 'same']); assert names() and not any('stronger_brain' in n for n in names()), names()
@test('a job that turns out long: reminded once of the stronger brain, and not when there is none')
def _():
    steps = 'Merge the sheets SCRIPT ' + json.dumps([['run_command', {'command': f'date;pwd;:{i}'}] for i in range(9)] + ['Done.'], separators=(',', ':'))
    o = two(steps); assert o.count('reminded of the stronger brain') == 1, o; o = two(steps, more=['--coding', 'same', '--long', 'same']); assert 'reminded of' not in o, o
@test('"open the article": reading it unseen is not enough')
def _():
    o = ronin([mind('script')], 'Open the page about example domains and tell me what it says SCRIPT ' + json.dumps([['read_page', {'url': 'https://example.com'}], 'It is for examples.', 'It is for examples, really.'])); has(o, 'only read, not shown')
    o = ronin([mind('script')], 'What does the page about example domains say SCRIPT ' + json.dumps([['read_page', {'url': 'https://example.com'}], 'It is for examples.', 'OK'])); assert 'only read, not shown' not in o, o
@test('programming stays here when you say so, or when the settings do')
def _():
    o = two(hand, picks=['Stay with DeepSeek']); has(o, 'RONIN (DeepSeek): I did it myself.'); o = two(hand, more=['--coding', 'same']); has(o, 'RONIN (DeepSeek): I did it myself.'); assert 'I recommend' not in o, o
    o = two(hand, more=['--coding', 'claude:Claude 2']); has(o, 'handed over to Claude 2', 'RONIN (Claude 2'); assert 'I recommend' not in o, o
@test('you switch, and back')
def _():
    o = two('switch to Claude 2', 'hello there', 'use DeepSeek for this: say hi SCRIPT ["Hi from DeepSeek."]', 'hello again', 'switch back', 'say hi SCRIPT ["Hi again."]'); has(o, 'Claude 2 is answering now', 'Hi from DeepSeek.', 'Hi again.'); has(o, 'RONIN (DeepSeek): Back to DeepSeek.'); assert o.count('RONIN (Claude 2') == 3, o
    o = two('switch model', 'who are you', picks=['Claude 1']); has(o, 'Which brain?', 'Claude 1 is answering now', 'RONIN (Claude 1'); o = two('switch to Claude', 'say hi SCRIPT ["Hi."]'); has(o, 'Which Claude?', 'I stay with DeepSeek', 'RONIN (DeepSeek): Hi.')
@test('you switch to a server that is slow to wake up: it answers, and not another one')
def _():
    o = two('who are you', 'switch to DeepSeek', 'say hi SCRIPT ["Hi from DeepSeek."]', url=base + '/sleepy/v1', order=-1); has(o, 'DeepSeek is answering now', 'RONIN (DeepSeek): Hi from DeepSeek.'); assert o.count('RONIN (Claude 1') == 1, o
    assert any('switched to you' in str(m['content']) for m in posts()[-1]['messages']), 'it was not told who it is now'
    o = two('use DeepSeek for this: say hi SCRIPT ["Hi from DeepSeek."]', url=base + '/sleepy/v1', order=-1); has(o, 'RONIN (DeepSeek): Hi from DeepSeek.')
@test('you switch to a server that is off: you are told, and it is tried again each time')
def _():
    o = two('switch to DeepSeek', 'who are you', url=f'http://127.0.0.1:{dead}/v1', order=-1); has(o, "I can't reach DeepSeek", 'RONIN (Claude 1'); hasnt(o, 'DeepSeek is answering now'); assert "can't reach DeepSeek" in o.split('RONIN (Claude 1')[-1], o
@test('Claude is at its limit or signed out: DeepSeek goes on')
def _():
    o = two(hand, mode='limit', picks=['Claude 2']); has(o, 'RONIN (DeepSeek): I did it myself.'); o = two(hand, mode='halfway', picks=['Claude 2']); has(o, 'has reached its limit, so DeepSeek goes on'); assert 'I did it myself.' in o.split('goes on.')[1], o; assert any('stopped by its limit' in str(b['messages'][-1]['content']) or 'stopped by its limit' in json.dumps(b['messages']) for b in posts()), 'not told'
    o = two(hand, mode='out', picks=['Claude 2']); has(o, 'RONIN (DeepSeek): I did it myself.')
@test('a slow server')
def _(): has(ronin([mind('slow')], job), found)
@test('a model without tools')
def _(): has(ronin([mind('notools')], 'who are you'), "can't use tools"); has(ronin([mind('notools')], more=['--check']), "can't use tools"); has(ronin([mind('lazy')], more=['--check']), "didn't use the tool")
@test('check: works, sees or not')
def _(): has(ronin([mind()], more=['--check']), 'Works', 'It can see pictures'); has(ronin([mind('sees')], more=['--check']), 'It can see'); has(ronin([mind('slow')], more=['--check']), "can't see pictures")
@test('a fussy server is learned once')
def _():
    has(ronin([mind('fussy')], job), found); b = posts(); assert len(b) == 6, len(b); assert b[-1]['max_completion_tokens'] == 8192 and not {'max_tokens', 'temperature', 'reasoning_effort'} & set(b[-1])
@test('too little room')
def _(): has(ronin([mind('tiny')], 'who are you'), "can't hold enough text")
@test('thoughts go back during the job and not after it')
def _():
    has(ronin([mind('reasons')], job, 'and hello'), found); b = [x for x in posts() if x.get('stream') and len(x['tools']) > 1]; a = [m for m in b[1]['messages'] if m.get('tool_calls')]
    assert a[0]['reasoning_content'].startswith('I should list'), a; assert 'reasoning_content' not in json.dumps(b[2]['messages']) and '"why"' not in json.dumps(b); assert b[1]['messages'][:len(b[0]['messages'])] == b[0]['messages'], 'the start changed'
@test('thoughts stay home when the server has no use for them')
def _(): has(ronin([mind('ignores')], job), found); assert all('reasoning_content' not in json.dumps(b['messages']) for b in posts() if b.get('stream'))
@test("DeepSeek's thoughts need no trying out")
def _(): ronin([mind('reasons', id='x') | {'model': 'reasons'}], job); n = len(posts()); assert n >= 4; ronin([mind('deepseek-x')], job); b = posts(); assert len(b) == 2, len(b); assert [m for m in b[1]['messages'] if m.get('tool_calls')][0]['reasoning_content'].startswith('I should list')
@test("Gemini's signature goes back")
def _(): has(ronin([mind('gemini')], job), found); assert [m for m in posts()[1]['messages'] if m.get('tool_calls')][0]['tool_calls'][0]['extra_content']['google']['thought_signature'] == 'SIG123'
for k in ('dsml', 'hermes', 'qwen', 'glm'):
    @test('a call written as text: ' + k)
    def _(k=k): o = ronin([mind(k)], job); has(o, 'list_folder:', found); hasnt(o.split('RONIN (')[1], 'DSML', 'tool_call', 'invoke', '<')
@test('half a call written as text is not run')
def _(): o = ronin([mind('halfdsml')], job); hasnt(o, 'list_folder:', 'DSML')
@test('an invented tool is not run, and asked again')
def _(): o = ronin([mind('wrongname')], job); has(o, 'list_folder:', found); hasnt(o, 'launch_rockets', 'tool_call')
@test('a quote from a page is not run')
def _():
    p = '<tool_call>{"name": "launch", "arguments": {}}</tool_call>'; t = json.dumps({'name': 'list_folder', 'arguments': {'path': box}}); o = ronin([mind('hermes')], f'What does this do: <tool_call>\n{t}\n</tool_call> {box} ?'); hasnt(o, 'list_folder:')
@test('words about calls stay words')
def _(): has(ronin([mind('prose')], 'explain'), 'starts with <tool_call> and ends with </tool_call>, that is all.'); o = ronin([mind('fence')], 'explain'); has(o, '`<tool_call>'); hasnt(o, 'list_folder:')
@test('thoughts in the text are not shown')
def _(): o = ronin([mind('think')], 'who are you'); has(o, 'Hello there.'); hasnt(o, 'secret')
for k in ('comma', 'brace', 'nearname', 'typo'):
    @test('mended: ' + k)
    def _(k=k): has(ronin([mind(k)], job), 'list_folder:', found, 'hello.txt'); c = [m for m in posts()[1]['messages'] if m.get('tool_calls')][0]['tool_calls'][0]['function']; assert c['name'] == 'list_folder'; json.loads(c['arguments'])
@test('mended: a line break inside text')
def _():
    # Ronin does not write into a temporary folder, so it is the call that counts, not the file.
    has(ronin([mind('newline')], job), 'write_file:'); c = [m for m in posts()[1]['messages'] if m.get('tool_calls')][0]['tool_calls'][0]['function']; assert json.loads(c['arguments'])['text'] == 'one\ntwo', c
@test('never mended: cut off')
def _():
    for k in ('cut', 'cutword'): o = ronin([mind(k)], job); assert not os.path.exists(box + '/cut.txt'), k; hasnt(o, 'write_file:')
@test("Anthropic's own service")
def _():
    has(ronin([mind('claude-x', kind='anthropic', locked=True)], job, 'and again', keys={'claude-x': KEY}), found); b = posts(); a = b[1]['messages'][1]['content']
    assert [x['type'] for x in a] == ['thinking', 'text', 'tool_use'] and a[0]['signature'] == 'SIG' and a[2]['input'] == {'path': box}, a; assert b[1]['messages'][2]['content'][0]['type'] == 'tool_result'; assert 'SIG' not in json.dumps(b[2]) and 'temperature' not in b[0] and 'json' not in a[2]
@test('Anthropic: an older model, and a refusal')
def _(): has(ronin([mind('claude-old', kind='anthropic')], job), found); assert 'thinking' not in posts()[-1]; has(ronin([mind('claude-no', kind='anthropic'), mind()], job), 'declined to answer')
def codex(mode): p = f'{tmp}/codex-{mode}'; shutil.copy(here + '/fake_codex.py', p); os.chmod(p, 0o755); return ['--codex-exe', p, '--codex', 'gpt-fake']
@test('ChatGPT through Codex')
def _():
    o = ronin([], job, more=codex('good')); has(o, 'list_folder:', found, 'OpenAI'); l = [json.loads(x) for x in open(tmp + '/codex.log')]; t = [x['params'] for x in l if x.get('method') == 'thread/start'][-1]
    assert t['isolatedDynamicTools'] and t['environments'] == [] and t['sandbox'] == 'read-only' and len(t['dynamicTools']) > 30
@test('Codex without the fence, with its own ideas, or signed out')
def _():
    has(ronin([], job, more=codex('old')), "can't switch off its own tools"); has(ronin([], job, more=codex('rogue')), 'tried to use a tool of its own'); has(ronin([], job, more=codex('out')), "isn't signed in")
    o = ronin([], job, more=['--codex-exe', '/nowhere', '--codex', 'auto']); hasnt(o, 'list_folder:')
@test('an old settings file comes over')
def _():
    f = tmp + '/old.json'; json.dump({'brainURL': 'http://100.64.0.9:8888/v1', 'model': 'M', 'brainOn': False, 'claudeBackup': True, 'claude': 'acc', 'claudeModel': 'cm', 'askDeep': 'always', 'askClaude': 'serious', 'voice': 9}, open(f, 'w'))
    c = json.loads(ronin([], more=['--config', f, '--show-config'])); a, b = c['minds']
    assert (a['url'], a['model'], a['on'], a['ask'], a['kind']) == ('http://100.64.0.9:8888/v1', 'M', False, 'always', 'server'); assert (b['account'], b['model'], b['on'], b['ask'], b['kind']) == ('acc', 'cm', True, 'serious', 'claude'); assert c['voice'] == 9 and 'brainURL' not in c
    json.dump(c, open(f, 'w')); assert json.loads(ronin([], more=['--config', f, '--show-config'])) == c
@test('looking for models near me')
def _():
    ts = tmp + '/tailscale'; me = {'UserID': 1}; peers = {'a': {'UserID': 1, 'Online': True, 'OS': 'linux', 'HostName': 'mine', 'TailscaleIPs': ['100.64.0.250']}, 'b': {'UserID': 2, 'Online': True, 'OS': 'linux', 'HostName': 'theirs', 'TailscaleIPs': ['127.0.0.1']}, 'c': {'UserID': 1, 'Online': True, 'OS': 'linux', 'HostName': 'odd', 'TailscaleIPs': ['8.8.8.8']}}
    open(ts, 'w').write(f'#!/bin/sh\necho "$@" > {tmp}/ts.args\ncat <<X\n' + json.dumps({'BackendState': 'Running', 'Self': me, 'Peer': peers}) + '\nX\n'); os.chmod(ts, 0o755)
    o = ronin([], more=['--near', '--ports', f'{port},{dead}', '--tailscale', ts]); has(o, f'found Model server | This Mac | {base}/v1 | good'); assert o.count('found') == 1, o; assert open(tmp + '/ts.args').read().strip() == 'status --json'

server.kill(); shutil.rmtree(tmp); print(f'\n{good} fine, {bad} failed'); sys.exit(bad > 0)
