#!/usr/bin/env python3
"""Tests of the notes tools on a small made-up vault. No model, no internet.
   app/bench/notes/run.py app/build-v"""
import datetime, json, os, re, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
app = os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin'); good = bad = 0; today = datetime.date.today().isoformat(); me = subprocess.run(['id', '-F'], capture_output=True, text=True).stdout.split()[0]
os.makedirs(os.path.expanduser('~/Ronin Bench'), exist_ok=True); top = tempfile.mkdtemp(prefix='notes-', dir=os.path.expanduser('~/Ronin Bench')); os.environ['RONIN_TRIAL'] = tempfile.mkdtemp()
def yes(what, ok, out=''):
    global good, bad
    if ok: good += 1; print('ok   ', what)
    else: bad += 1; print('FAIL ', what, '\n' + out[-1800:] if bad < 4 else '')
FILES = {
'AGENTS.md': '# Rules\nLog every change in Log.md under the start mark.\n',
'Inbox.md': f'''# Inbox
Text before.

## Open
- [ ] **Call the bank** (`Home`): Ask about the card.
> [!more]- Details
> They close at five. (added 2026-12-20)
- [ ] Buy paper
- [ ] Plan the trip
  - [ ] book the train
  - [x] ask for leave
- [x] Old thing

```
- [ ] only an example
```

## Done
- [x] **Earlier** ✅ 2026-12-01

## Links
- a link
''',
'Meetings/2026-12-22 Weekly.md': f'''# Weekly
## Action items
- [ ] {me}: send the slides to Anna
- [ ] Anna Berg / Tom: check the numbers
- [ ] Team: clean the board
- [ ] Buy paper
> - [ ] {me}: quoted thing
>   - more about it
''',
'Projects/Alpha.md': '# Alpha\n* [ ] Fix the login: it fails on Mondays\n1. [ ] Numbered one\n',
'Log.md': '# Log\n<!-- start -->\n- 2026-12-01: old line\n<!-- end -->\n', 'Windows.md': '# W\r\n- [ ] windows line\r\nlast', 'Templates/Meeting.md': '- [ ] template thing\n', 'Passwords.md': '- [ ] secret thing\n'}
def vault(name, files=FILES):
    d = os.path.join(top, name)
    for f, t in files.items(): p = os.path.join(d, f); os.makedirs(os.path.dirname(p), exist_ok=True); open(p, 'w', newline='').write(t)
    return d
def run(d, *calls, more=('--yes',)):
    a = [app, '--quiet', '--cut', '60000', *more]
    for n, x in calls: a += ['--tool', n, json.dumps({'folder': d, **x})]
    r = subprocess.run(a, capture_output=True, text=True, timeout=100); return r.stdout + r.stderr
def text(d, f): return open(os.path.join(d, f), newline='').read()
def pick(n, words, **more): return {'number': n, 'text': words, **more}
def num(out, what): return int(re.search(r'^\s+(\d+)\. \S+ .*' + re.escape(what), out, re.M)[1])
def seen():
    d = vault('a'); o = run(d, ('notes_todo', {}))
    own = o.split("The user's own:")[1].split('For nobody by name:')[0]; no = o.split('For nobody by name:')[1].split('Of other people')[0]
    for x in ['Call the bank', 'They close at five', 'Plan the trip', 'book the train', 'send the slides', 'quoted thing']: yes('own: ' + x, x in own, o)
    for x in ['Fix the login', 'Numbered one', 'windows line']: yes('nobody: ' + x, x in no, o)
    for x in ['only an example', 'Old thing', 'template thing', 'secret thing', 'check the numbers']: yes('left out: ' + x, x not in o, o)
    yes('others are counted', 'Anna Berg / Tom 1' in o and 'Team 1' in o, o); yes('the date in the details counts', '2026-12-20 **Call the bank**' in o, o); yes('the date of the meeting counts', f'2026-12-22 {me}: send' in o, o)
    yes('the rules come along', 'Log every change' in o, o); yes('marked as outside text', 'Outside text' in o, o)
    f = run(d, ('notes_todo', {'words': 'anna numbers'})); yes('words find what others have to do', 'check the numbers' in f and 'Call the bank' not in f, f)
def done():
    d = vault('b'); o = run(d, ('notes_todo', {})); b, p, t, s, q, w = [num(o, x) for x in ['Call the bank', 'Buy paper', 'Plan the trip', 'send the slides', 'quoted thing', 'windows line']]
    o = run(d, ('notes_todo', {}), ('notes_done', {'done': [pick(b, 'Call the bank', note='told by phone'), pick(t, 'Plan the trip'), pick(s, 'send the slides'), pick(q, 'quoted thing'), pick(w, 'windows line'), pick(p, 'Buy paper'), pick(b, '**Call the bank** (`Home`)')], 'add': [{'file': 'Log.md', 'under': '<!-- start -->', 'text': '- today: bank'}, {'file': 'Projects/Alpha.md', 'text': 'The end'}, {'file': '../a/Log.md', 'text': 'no'}, {'file': 'Log.md', 'under': 'nowhere', 'text': 'x'}]})); i = text(d, 'Inbox.md')
    yes('moved to Done with its details, newest first', i.split('## Done\n')[1].startswith(f'- [x] Buy paper ✅ {today}\n- [x] Plan the trip ✅ {today}\n  - [ ] book the train\n  - [x] ask for leave\n- [x] **Call the bank** (`Home`): Ask about the card. ✅ {today}\n> [!more]- Details\n> They close at five. (added 2026-12-20)\n> - ✅ {today} told by phone\n- [x] **Earlier** ✅ 2026-12-01\n\n## Links\n- a link\n'), i)
    yes('the rest of the note is as it was', i.startswith('# Inbox\nText before.\n\n## Open\n- [x] Old thing\n\n```\n- [ ] only an example\n```\n\n## Done\n'), i)
    m = text(d, 'Meetings/2026-12-22 Weekly.md'); yes('ticked where it was', f'- [x] {me}: send the slides to Anna ✅ {today}\n' in m and f'> - [x] {me}: quoted thing ✅ {today}\n>   - more' in m and '- [ ] Buy paper' in m, m)
    yes('says the same is still open elsewhere', 'still open here' in o and 'Weekly' in o.split('still open here')[1], o); yes('says what is under it is open', '1 smaller' in o, o)
    yes('Windows lines and the missing last line stay', text(d, 'Windows.md') == f'# W\r\n- [x] windows line ✅ {today}\r\nlast', text(d, 'Windows.md'))
    yes('log line right under the mark', text(d, 'Log.md') == '# Log\n<!-- start -->\n- today: bank\n- 2026-12-01: old line\n<!-- end -->\n', text(d, 'Log.md')); yes('added at the end', text(d, 'Projects/Alpha.md').endswith('one\nThe end\n'))
    yes('nothing outside the notes, no guessed place', o.count('is not a note in') == 1 and 'has no line "nowhere"' in o, o)
def edges():
    plain = {'todo.md': '- [ ] one\n- [ ] one\n- [ ] two'}; d = vault('c', plain); o = run(d, ('notes_todo', {}), ('notes_done', {'done': [pick(2, 'one')]}))
    yes('no date where these notes have none, the right one of two alike', text(d, 'todo.md') == '- [ ] one\n- [x] one\n- [ ] two', text(d, 'todo.md') + o)
    o = run(d, ('notes_done', {'done': [pick(1, 'one')]})); yes('unknown number changes nothing', 'Nothing changed' in o and 'notes_todo first' in o, o)
    o = run(d, ('notes_todo', {}), ('notes_done', {'done': [pick(1, 'one')]}), more=('--no',)) ; yes('a No changes nothing', 'asks:' not in o or text(d, 'todo.md').startswith('- [ ] one'), o)
    e = vault('d', {'todo.md': '- [ ] one\n## ✅ Done\n\n## Other\n- [ ] two\n'}); run(e, ('notes_todo', {}), ('notes_done', {'done': [pick(1, 'one'), pick(2, 'two')]})); yes('empty part for done things', text(e, 'todo.md') == '## ✅ Done\n\n- [x] two\n- [x] one\n## Other\n', text(e, 'todo.md'))
    f = vault('f', {'todo.md': '- [ ] Call the bank\n- [ ] Buy paper\n- [ ] Water the plants\n'}); o = run(f, ('notes_todo', {}), ('notes_done', {'done': [pick(2, 'Water the plants'), {'number': 1}]})); yes('a number that is not the to-do he means changes nothing, and he is told the right one', 'Nothing changed' in o and 'Number 3 fits' in o and 'which to-do you mean' in o and '[x]' not in text(f, 'todo.md'), o)
    o = run(d + '/none', ('notes_todo', {})); yes('a folder that is not there', "isn't there" in o, o); o = run('~', ('notes_todo', {})); yes('not the whole home folder', 'notes themselves' in o, o)
def search():
    env = dict(os.environ, PATH='/usr/bin:/bin'); d = vault('e'); r = lambda **a: subprocess.run([app, '--quiet', '--cut', '9000', '--tool', 'search_files', json.dumps({'folder': d, **a})], capture_output=True, text=True, env=env).stdout
    a, b, c = r(words='buy pap(er|a)'), r(), r(words='bank', files='Log*'); yes('search works on a Mac without rg', a.count('Buy paper') == 2 and 'Inbox.md\n  8:' in a, a); yes('listing too', 'Projects/Alpha.md' in b and 'Passwords' not in b, b); yes('only files like this', 'Nothing found' in c, c)
try:
    with ThreadPoolExecutor(4) as p: [x.result() for x in [p.submit(f) for f in (seen, done, edges, search)]]
finally: shutil.rmtree(top)
print(f'{good} good, {bad} bad'); sys.exit(bad > 0)
