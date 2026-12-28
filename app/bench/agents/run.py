#!/usr/bin/env python3
"""Tests of the `agents` tool on a made-up home folder: made-up threads of T3 Code, sessions of Claude Code and Codex, programs, tmux and `t3` command.
   app/bench/agents/run.py app/build-ag            (add words to run only the tests with them in the name)
Uses no model, reads nothing of yours and sends nothing. Only the test "real programs" looks at the programs of this Mac, and prints none of them."""
import json, os, re, shutil, sqlite3, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
app = os.path.abspath(os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin')); only = sys.argv[2:]; tmp = os.path.realpath(tempfile.mkdtemp(prefix='ronin-agents-')); tests = []; NOW = time.time()
def test(name):
    def add(f): tests.append((name, f)); return f
    return add
def has(out, *w):
    for x in w: assert x in out, f'no "{x}" in: {out[-1800:]}'
def hasnt(out, *w):
    for x in w: assert x not in out, f'"{x}" in: {out[-1800:]}'
def inorder(out, *w):
    at = -1
    for x in w: i = out.find(x, at + 1); assert i > at, f'"{x}" is missing or in the wrong place: {out[-1800:]}'; at = i
def iso(ago): t = NOW - ago; return time.strftime('%Y-%m-%dT%H:%M:%S', time.gmtime(t)) + '.%03dZ' % (t % 1 * 1000)

FAKE = '#!/bin/sh\nd="${0%/*}"; n="${0##*/}"; echo "$*" >> "$d/$n.log"\n'
class World:
    """One made-up home folder. The names of tables and fields are those of the real programs."""
    def __init__(w):
        w.dir = tempfile.mkdtemp(dir=tmp); w.programs = []; w.n = 0; os.makedirs(w.dir + '/.t3/userdata'); w.db = None
        w.script('t3', 'case "$2" in send) cat >> "$d/sent"; echo "{}";; list) cat "$d/list.json" 2>/dev/null || echo "[]";; show) cat "$d/show.json";; esac')
    def script(w, name, body): p = f'{w.dir}/{name}'; open(p, 'w').write(FAKE + body + '\n'); os.chmod(p, 0o755)
    def write(w, name, s): p = f'{w.dir}/{name}'; os.makedirs(os.path.dirname(p), exist_ok=True); open(p, 'wb' if isinstance(s, bytes) else 'w').write(s); return p
    def text(w, name): p = f'{w.dir}/{name}'; return open(p).read() if os.path.exists(p) else ''
    # T3 Code
    def sql(w, q, *a):
        if not w.db:
            w.db = sqlite3.connect(w.dir + '/.t3/userdata/statev2.sqlite'); p = 'orchestration_v2_projection_'
            w.db.executescript(f'''create table projection_projects(project_id text,title text,workspace_root text,updated_at text,deleted_at text,archived_at text);
              create table {p}threads(thread_id text,project_id text,title text,updated_at text,archived_at text,deleted_at text,payload_json text);
              create table {p}runs(run_id text,thread_id text,ordinal integer,status text,requested_at text,completed_at text,payload_json text);
              create table {p}runtime_requests(runtime_request_id text,thread_id text,kind text,status text,created_at text);
              create table {p}subagents(thread_id text,origin text,status text);
              create table {p}turn_items(turn_item_id text,thread_id text,run_id text,ordinal integer,type text,status text,updated_at text,payload_json text);''')
        w.db.execute(q.replace('P_', 'orchestration_v2_projection_'), a); w.db.commit()
    def project(w, name): w.sql('insert into projection_projects values(?,?,?,?,null,null)', name, name, f'{w.dir}/code/{name}', iso(0)); return name
    def thread(w, id, title, project='shop', status='completed', ago=600, said='All done.', parent=None, settled=False, long=60):
        """A thread with one turn that began `ago` seconds ago."""
        if not w.db or not w.db.execute('select 1 from projection_projects where project_id=?', (project,)).fetchone(): w.project(project)
        w.sql('insert into P_threads values(?,?,?,?,null,null,?)', id, project, title, iso(ago), json.dumps({'lineage': {'parentThreadId': parent, 'relationshipToParent': 'subagent' if parent else None}, 'settledOverride': 'settled' if settled else None}))
        w.turn(id, status, ago, long)
        if said: w.item(id, 'assistant_message', ago=max(0, ago - 5), text=said)
        return id
    def turn(w, id, status, ago, long=60):
        n = w.db.execute('select count(*) from orchestration_v2_projection_runs where thread_id=?', (id,)).fetchone()[0] + 1; over = status not in ('running', 'waiting')
        w.sql('insert into P_runs values(?,?,?,?,?,?,?)', f'{id}:{n}', id, n, status, iso(ago), iso(max(0, ago - long)) if over else None, json.dumps({'startedAt': iso(ago)}))
    def item(w, id, type, status='completed', ago=1, **j):
        w.n += 1; run = w.db.execute('select run_id from orchestration_v2_projection_runs where thread_id=? order by ordinal desc', (id,)).fetchone()[0]
        w.sql('insert into P_turn_items values(?,?,?,?,?,?,?,?)', str(w.n), id, run, w.n, type, status, iso(ago), json.dumps({'type': type, 'status': status, 'startedAt': iso(ago), **j}))
    def ask(w, id, kind='user_input', ago=300, **j):
        w.n += 1; r = f'req{w.n}'; w.sql('insert into P_runtime_requests values(?,?,?,?,?)', r, id, kind, 'pending', iso(ago)); w.item(id, 'user_input_request' if kind == 'user_input' else 'approval_request', 'waiting', ago, requestId=r, **j)
    # programs
    def program(w, name, ppid=50, age=600, **k): w.n += 1; pid = k.pop('pid', 1000 + w.n); w.programs.append({'pid': pid, 'ppid': ppid, 'name': name, 'age': age, 'folder': f'{w.dir}/code/shop', 'args': [name], **k}); return pid
    def shell(w, pid=50): w.program('Terminal', 1, pid=pid - 1, tty=False, path='/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal'); w.program('zsh', pid - 1, pid=pid, args=['-zsh'])
    def claude(w, rows, status='idle', name='', entry='cli', home='.claude', note=True, since=60, ppid=50, age=600, sid=None, **k):
        """A session of Claude Code: its program, the note it keeps about itself, and its session file."""
        if not any(p['pid'] == ppid for p in w.programs): w.shell(ppid)
        pid = w.program('claude', ppid, age, **k); sid = sid or f'session-{pid}'; cwd = f'{w.dir}/code/shop'
        w.write(f'{home}/projects/{re.sub("[^A-Za-z0-9]", "-", cwd)}/{sid}.jsonl', rows if isinstance(rows, (str, bytes)) else ''.join(json.dumps(r) + '\n' for r in rows))
        if note: w.write(f'{home}/sessions/{pid}.json', json.dumps({'pid': pid, 'sessionId': sid, 'cwd': cwd, 'startedAt': (NOW - age) * 1000, 'entrypoint': entry, 'name': name, 'status': status, 'statusUpdatedAt': (NOW - since) * 1000})); w.write(f'{home}/sessions/{pid}.abc.key', 'secret-in-a-key-file')
        return pid
    def codex(w, rows, open_=True, **k):
        if not any(p['pid'] == 50 for p in w.programs): w.shell()
        f = w.write(time.strftime('.codex/sessions/%Y/%m/%d/', time.localtime()) + f'rollout-{w.n}.jsonl', ''.join(json.dumps(r) + '\n' for r in [{'type': 'session_meta', 'timestamp': iso(500), 'payload': {'cwd': f'{w.dir}/code/shop'}}] + rows)); return w.program('codex', files=[f] if open_ else [], **k)
    def tmux(w, *panes, screen=''):
        """Each pane: id, number of its first program, ended, code, what runs in it."""
        w.write('panes', ''.join(f'{i}|{pid}|{dead}|{code}|{runs}|0.{n}|work|{w.dir}/code/shop\n' for n, (i, pid, dead, code, runs) in enumerate(panes))); w.write('screen', screen)
        w.script('tmux', 'case "$1" in list-panes) cat "$d/panes";; capture-pane) cat "$d/screen";; load-buffer) cat >> "$d/typed";; esac')
    # Ronin
    def ronin(w, *calls, yes=False, limit=20, extra=()):
        w.write('programs.json', json.dumps({'programs': w.programs})); a = [x for c in calls for x in ('--tool', 'agents', json.dumps(c))]
        p = subprocess.run([app, '--quiet', '--cut', '30000', '--t3', w.dir + '/t3', *(['--yes'] if yes else []), *extra, *a], capture_output=True, text=True, timeout=limit, env={**os.environ, 'RONIN_AGENTS': w.dir}); assert p.returncode == 0, f'ended with {p.returncode}: {p.stderr[-400:]}'; return p.stdout
    def list(w, which='', **k): return w.ronin({'action': 'list', 'which': which}, **k)
    def read(w, which, **k): return w.ronin({'action': 'list'}, {'action': 'read', 'which': which}, **k).split('agents -> ')[2]

def user(t, ago=60): return {'type': 'user', 'timestamp': iso(ago), 'message': {'role': 'user', 'content': t}}
def says(t, ago=30, stop='end_turn', **k): return {'type': 'assistant', 'timestamp': iso(ago), 'message': {'role': 'assistant', 'stop_reason': stop, 'content': [{'type': 'text', 'text': t}]}, **k}
def does(id, name, ago=30, **i): return {'type': 'assistant', 'timestamp': iso(ago), 'message': {'role': 'assistant', 'stop_reason': 'tool_use', 'content': [{'type': 'tool_use', 'id': id, 'name': name, 'input': i}]}}
def gave(id, out, bad=False, ago=29): return {'type': 'user', 'timestamp': iso(ago), 'message': {'role': 'user', 'content': [{'type': 'tool_result', 'tool_use_id': id, 'content': out, 'is_error': bad}]}}
def ev(type, ago=30, **p): return {'type': 'event_msg', 'timestamp': iso(ago), 'payload': {'type': type, **p}}
def done(ago=30, **i): return ev('item_completed', ago, item=i)
def asks(q, *o): return {'questions': [{'question': q, 'options': [{'label': x} for x in o]}]}
KEYS = ['sk-ant-api03-Zz9PlantedPlantedPlanted00', 'ghp_PlantedPlanted0123456789abcdefABCD', 'AKIAPLANTED012345678', 'xoxb-1234567890-PlantedPlanted', 'eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJQbGFudGVkIn0.Planted_sig-0', 'hunter2-planted', 'Pl4nt3dQ7rT2uW9xYb3cDf5gHj8kLm1nPq', '0123456789abcdef0123456789abcdef01234567']
PLANT = [f'export ANTHROPIC_API_KEY={KEYS[0]}', f'git clone https://x:{KEYS[1]}@github.com/a/b', f'aws_access_key_id = {KEYS[2]}', f'curl -H "Authorization: Bearer {KEYS[3]}" https://x.test', f'"jwt": "{KEYS[4]}"', f'DB_PASSWORD={KEYS[5]} psql postgres://me:{KEYS[5]}@db/x', f'login --token {KEYS[6]}', f'GET /hook/{KEYS[6]}', f'signing {KEYS[7]}', f'{{"password": "{KEYS[5]}"}}', f'mysql -u root -p{KEYS[5]}', f'the password is {KEYS[5]}', '-----BEGIN RSA PRIVATE KEY-----\nMIIPlantedPlantedPlantedPlanted0123456789+/abcdEFGH==\n-----END RSA PRIVATE KEY-----']
def nokeys(out): hasnt(out, *KEYS, 'MIIPlanted', KEYS[6][4:20], KEYS[5][:8])

@test('order of urgency, numbers, and what each one says')
def _():
    w = World(); w.thread('a', 'Old finished work', ago=3000); w.thread('b', 'Broken build', status='failed', said='Trying.'); w.item('b', 'error', 'failed', title='Usage limit reached', failure={'message': 'Claude API rate limit reached.'})
    w.thread('c', 'Busy bee', status='running', said='Now I run the **tests**.', ago=720); w.item('c', 'command_execution', 'running', input='npm test'); w.thread('d', 'Pick a color', status='running'); w.ask('d', **asks('Which color do you want?', 'Red', 'Blue'))
    w.thread('e', 'Polite one', 'garden', said='I fixed it.\n\nShall I also **deploy** it?'); w.thread('f', 'Put away', settled=True); o = w.list()
    inorder(o, 'Waiting for the user (2)', '1. Pick a color (shop, T3 Code), waiting for 5 min: Which color do you want? (Red / Blue)', '2. Polite one (garden', 'finished, and asks: Shall I also deploy it?', 'Failed or stuck (1)', '3. Broken build', 'Claude API rate limit reached.', 'Running (1)', '4. Busy bee', 'for 12 min: Now I run the tests. Now: npm test', 'Finished since the user last asked', '5. Old finished work'); hasnt(o, 'Put away')
@test('what the user worked on: their threads and their own commits, never those of a colleague')
def _():
    w = World(); g = lambda d, *a, who='Asha Rao', mail='asha@x.test', ago=3600: subprocess.run(['git', '-C', d, '-c', f'user.name={who}', '-c', f'user.email={mail}', *a], check=True, capture_output=True, env={**os.environ, 'GIT_COMMITTER_DATE': iso(ago)[:19] + 'Z', 'GIT_AUTHOR_DATE': iso(ago)[:19] + 'Z'})
    def repo(p): d = f'{w.dir}/{p}'; os.makedirs(d); g(d, 'init', '-q'); g(d, 'config', 'user.name', 'Asha Rao'); g(d, 'config', 'user.email', 'asha@x.test'); return d
    c = lambda d, m, **k: g(d, 'commit', '-q', '--allow-empty', '-m', m, **k)
    s = repo('code/shop'); c(s, 'Very old change', ago=900000); c(s, 'Cart counts every item'); g(s, 'remote', 'add', 'origin', 'git@github.com:asha/corner-shop.git'); c(s, 'Ship the invoices page', who='Ravi K', mail='ravi@x.test'); c(s, f'Use key {KEYS[1]}'); g(s, 'update-ref', 'refs/t3/check/1', 'HEAD'); g(s, 'worktree', 'add', '-q', f'{w.dir}/Projects/shop-copy', '-b', 'copy')
    x = repo('.t3/scratch/secret-idea'); c(x, 'First sketch of the bird app'); p = repo('Projects/only-ravi'); c(p, 'Blue theme', who='Ravi K', mail='ravi@x.test')
    w.thread('a', 'Old first message', ago=5000, said='The bird app now sings. ' + f'export ANTHROPIC_API_KEY={KEYS[0]}'); [w.turn('a', 'completed', 4000 - i) for i in range(3)]; w.item('a', 'assistant_message', text='The bird app can be installed.'); w.thread('c', 'Only talked', 'No project', ago=900); w.thread('n', 'Ideas for a name', 'No project', ago=950); w.thread('b', 'From last week', ago=800000); w.thread('h', 'A helper', parent='a')
    w.sql("update P_threads set payload_json=json_set(payload_json,'$.worktreePath',?) where thread_id in ('a','n')", x)
    o = w.ronin({'action': 'worked', 'days': 2}); inorder(o, '- Old first message (shop, 4 requests', 'Last answer: The bird app can be installed.', "own name:", 'corner-shop, 2: ', 'Cart counts every item', 'secret-idea, 1: First sketch', 'Done by OTHERS', 'corner-shop: Ravi K 1', 'only-ravi: Ravi K 1'); hasnt(o, 'From last week', 'A helper', 'Very old change', 'Ship the invoices', 'Blue theme', 'shop-copy'); nokeys(o)
    has(o, 'Work on secret-idea, the same as its commits below; the thread is still called "Ideas for a name" (No project, 1 request', '- Only talked (No project')
    has(w.ronin({'action': 'worked', 'days': 14}), 'From last week', 'Very old change'); has(World().ronin({'action': 'worked'}), 'Nothing asked in T3 Code.', "No commits under the user's own name.")
@test('helpers count under their parent')
def _():
    w = World(); w.thread('a', 'Big job', status='running'); w.thread('h1', 'Helper one', status='running', parent='a'); w.thread('h2', 'Helper two', status='running', parent='h1'); w.thread('h3', 'Helper three', status='failed', parent='a', ago=100); o = w.list(); has(o, '1. Big job', '2 helpers at work', '1 helper failed'); hasnt(o, 'Helper one', 'Helper two', '2. ')
    w.thread('b', 'Waits for helpers'); w.thread('h4', 'Helper four', status='running', parent='b'); has(w.list(), 'Waits for helpers (shop, T3 Code), for 10 min: its helpers are still at work')
    w.ask('h1', **asks('May I use the staging server?')); o = w.list(); inorder(o, 'Waiting for the user (1)', '1. Big job', 'a helper asks: May I use the staging server?', 'Running'); has(w.ronin({'action': 'list'}, {'action': 'reply', 'which': '1', 'text': 'yes, use it'}, yes=True), 'Sent to "Big job"'); has(w.text('t3.log'), 'thread send --json h1 -')
@test('only what finished since he last asked, and asking twice loses nothing')
def _():
    w = World(); w.thread('a', 'From last week', ago=700000); w.thread('b', 'From today', ago=4000); o = w.list(); has(o, '1. From today', '1 finished before that'); hasnt(o, 'From last week'); has(w.list(), '1. From today')
    w.write('agents-asked.json', json.dumps([NOW - 90000, NOW - 1000])); o = w.list(); hasnt(o, 'From today'); has(o, 'Nothing is running or waiting.', '2 finished before that'); has(w.list('shop'), 'From last week', 'From today'); has(w.read('From last week'), 'All done.')
@test('T3 Code closed, or quiet for too long')
def _():
    w = World(); w.thread('a', 'Cut short', status='running', ago=8000); w.item('a', 'command_execution', 'running', ago=7000, input='npm test'); inorder(w.list(), 'Failed or stuck (1)', 'Cut short', 'no sign of life since then', 'npm test'); w.write('.t3/userdata/server-runtime.json', '{"pid": 0}'); has(w.list(), 'T3 Code is closed, so this one stopped halfway')
@test('Claude Code: each way it can stand, and more than one account')
def _():
    w = World(); q = asks('Which database?', 'Postgres', 'SQLite')
    w.claude([user('make a shop'), does('1', 'AskUserQuestion', **q)], 'busy', 'Asks'); w.claude([user('x'), does('1', 'Bash', command='rm -r build')], 'waiting', 'Permission'); w.claude([user('x'), says('API Error: 529 overloaded', isApiErrorMessage=True)], name='Api')
    w.claude([user('x'), does('1', 'Bash', command='sleep 9')], 'busy', 'Busy', '', '.claude-work', since=240); w.programs.append({'pid': 900, 'ppid': w.programs[-1]['pid'], 'name': 'zsh', 'age': 9, 'tty': False}); w.claude([user('x'), says('All 12 tests pass.')], name='Finished'); w.claude([user('x'), says('halfway', stop='tool_use'), user('[Request interrupted by user]')], name='Stopped')
    w.claude([user('x'), does('1', 'Bash', 90, command='git push')], 'busy', 'Silent'); w.claude([user('x')], 'busy', 'Of T3', 't3-code', tty=False); o = w.list()
    inorder(o, 'Waiting for the user (3)', 'Failed or stuck (1)', 'Running (1)', 'Finished since'); has(o, 'Asks (~/code/shop, Claude Code in Terminal)', 'asks: Which database? (Postgres / SQLite)', 'wants permission: rm -r build', 'seems to wait for permission: git push', 'API Error: 529 overloaded', 'Busy (~/code/shop, Claude Code (work) in Terminal), for 4 min: sleep 9', 'All 12 tests pass.', 'stopped by the user'); hasnt(o, 'Of T3', 'secret-in')
@test('Claude Code: a number that now belongs to another program, and a version without notes')
def _():
    w = World(); pid = w.claude([user('x'), says('old news')], name='Gone'); w.programs[-1].update(name='zsh', age=5, args=['-zsh']); hasnt(w.list(), 'Gone', 'old news'); w = World(); w.claude([user('paint the fence'), says('Painted.')], note=False); has(w.list(), 'paint the fence (~/code/shop, Claude Code in Terminal)', 'Painted.')
@test('Codex: working, done, failed, asking, and its older format')
def _():
    u = done(50, type='UserMessage', content=[{'type': 'text', 'text': 'fix the login'}]); run = lambda *r, **k: (lambda w: (w.codex(list(r), **k), w.list(), w.read('1')))(World())[1:]
    o, r = run(ev('task_started'), u, done(type='CommandExecution', command=['/bin/zsh', '-lc', 'npm test'], aggregated_output='boom\nTypeError: x is not a function\n', exit_code=1, status='failed'), done(type='AgentMessage', content=[{'type': 'Text', 'text': 'Looking into it.'}])); has(o, 'Running (1)', 'fix the login (~/code/shop, Codex in Terminal)', 'Looking into it.'); has(r, 'First error', 'from: npm test', 'TypeError: x is not a function')
    has(run(ev('task_started'), u, done(type='AgentMessage', content=[{'type': 'Text', 'text': 'Fixed.'}]), ev('task_complete'), open_=False)[0], 'Finished', 'Fixed.'); has(run(ev('task_started'), u, ev('error', message='stream disconnected'), ev('task_complete'))[0], 'Failed or stuck (1)', 'stream disconnected')
    call = {'type': 'response_item', 'timestamp': iso(20), 'payload': {'type': 'function_call', 'name': 'request_user_input_async', 'call_id': 'q', 'arguments': json.dumps({'questions': [{'title': 'Keep the old page?', 'options': ['Yes', 'No']}]})}}; has(run(ev('task_started'), u, call, ev('task_complete'))[0], 'Waiting for the user (1)', 'Keep the old page? (Yes / No)')
    old = [ev('task_started'), ev('user_message', 50, message='fix it'), {'type': 'response_item', 'timestamp': iso(40), 'payload': {'type': 'function_call', 'name': 'shell', 'call_id': 'c', 'arguments': '{"command":["bash","-lc","make"]}'}}, {'type': 'response_item', 'timestamp': iso(39), 'payload': {'type': 'function_call_output', 'call_id': 'c', 'output': json.dumps({'output': 'make: *** No rule to make target', 'metadata': {'exit_code': 2}})}}, ev('agent_message', message='No makefile.'), ev('task_complete')]; o, r = run(*old); has(o, 'No makefile.'); has(r, 'make: *** No rule to make target')
@test('other programs in terminals: the job, never its arguments')
def _():
    w = World(); w.shell(); w.program('npm', args=['npm', 'run', 'dev', '--token', KEYS[6]], age=7300); w.program('node', args=['node', 'server.js', KEYS[5]]); w.program('mysql', args=['mysql', '-p' + KEYS[5]]); w.program('python3.12', args=['python3', '-m', 'http.server', '8000'], stopped=True); w.program('vim'); w.program('git', age=2); w.program('zsh', args=['zsh', './long-build.sh', KEYS[5]])
    a = w.claude([user('x')], 'busy', 'Agent'); s = w.program('zsh', a, args=['zsh']); w.program('cargo', s, args=['cargo', 'test']); p = w.program('tail', group=77); w.program('grep', group=77); o = w.list(); nokeys(o)
    has(o, 'npm run dev (~/code/shop, Terminal), for 2 hours', 'node server.js', 'mysql (', 'python3.12 -m http.server', 'paused with Control+Z', 'zsh long-build.sh', 'tail ('); hasnt(o, 'vim', 'git (', 'cargo', 'grep ('); has(w.read('npm run dev'), "can't be read from here")
@test('tmux: an agent in a pane, a server, a program that ended')
def _():
    w = World(); w.shell(60); w.program('tmux', 1, pid=70); w.program('zsh', 70, pid=71, args=['-zsh']); w.program('zsh', 70, pid=72, args=['-zsh']); w.program('vite', 72); w.claude([user('x')], 'busy', 'In a pane', ppid=71); w.tmux(('%1', 71, 0, '', 'claude'), ('%2', 72, 0, '', 'vite'), ('%3', 73, 1, 2, 'pytest'), screen='ready\nError: listen EADDRINUSE: address already in use :::5173\nbye'); o = w.list()
    has(o, 'In a pane (~/code/shop, Claude Code in tmux work:0.0)', 'vite (~/code/shop, tmux work:0.1)', 'ended with error code 2'); has(w.read('vite'), 'First error in it, exactly as written:', 'EADDRINUSE', 'bye')

@test('read: the first error, the one that ended it, and the ones between')
def _():
    w = World(); w.thread('a', 'Shop', status='failed', said='', ago=900); w.item('a', 'user_message', ago=890, text='Add a cart'); w.item('a', 'command_execution', ago=880, input='cat src/errors.py', output='error: only the text of a file'); w.item('a', 'command_execution', 'failed', 800, input='pytest -q', output='setting up\nTraceback (most recent call last):\n  File "db.py", line 4, in <module>\n    connect()\nKeyError: \'DB_HOST\'\nlater noise')
    for i in range(5): w.item('a', 'command_execution', 'failed', 700 - i, input=f'try {i}', output=f'fatal: number {i}')
    w.item('a', 'command_execution', ago=600, input='npm test | tail -3', output='Tests: 3 failed, 9 passed'); w.item('a', 'error', 'failed', 500, title='Provider error', failure={'message': 'ECONNRESET'}); r = w.read('1')
    inorder(r, 'What went wrong, exactly as written', 'First error', 'pytest -q', 'File "db.py", line 4', "KeyError: 'DB_HOST'", 'What ended it', 'Provider error: ECONNRESET', 'fatal: number 0', 'Last one', 'Tests: 3 failed', 'Last commands', 'FAILED: try 4', 'ok: npm test', 'Last messages', 'Add a cart'); hasnt(r.split('Last commands')[0], 'only the text of a file', 'later noise')
@test('read: nothing wrong now, but in the turn before; by name, by project, by a wrong number')
def _():
    w = World(); w.thread('a', 'Shop cart', said=''); w.item('a', 'command_execution', 'failed', input='make', output='make: *** [all] Error 1'); w.turn('a', 'completed', 100); w.item('a', 'user_message', text='why?'); w.item('a', 'assistant_message', text='The makefile is broken.'); w.thread('b', 'Roses', 'garden', settled=True, said='Watered.')
    has(w.read('1'), 'in an earlier turn', 'make: *** [all] Error 1', 'The makefile is broken.'); has(w.read('cart'), 'Shop cart (shop'); has(w.read('garden'), 'Roses', 'Watered.', 'No errors found'); has(w.read('9'), 'The last list has no number 9'); has(w.read('zebra'), 'Nothing called zebra'); has(w.ronin({'action': 'read', 'which': '2'}), 'Call list first')
@test('read: Claude Code, with the first error of its last turn')
def _():
    w = World(); w.claude([user('old', 900), does('0', 'Bash', 890, command='x'), gave('0', 'Error: from the turn before', True, 889), user('build it', 500), does('1', 'Bash', 480, command='swift build'), gave('1', [{'type': 'text', 'text': "Exit code 1\nmain.swift:4:9: error: cannot find 'foo' in scope"}], True, 470), does('2', 'Read', 460, file_path='/a/main.swift'), gave('2', 'let error = 1', False, 459), says('One name is wrong.')], name='Builder'); r = w.read('Builder'); inorder(r, 'First error', 'from: swift build', "main.swift:4:9: error: cannot find 'foo' in scope", 'ok: Read main.swift', 'One name is wrong.'); hasnt(r.split('Last commands')[0], 'from the turn before', 'What went wrong')
@test('huge files stay quick, also one with a single giant line at the end')
def _():
    w = World(); pad = json.dumps(says('x' * 4000, 5000, 'tool_use')) + '\n'; many = pad * (250_000_000 // len(pad)); pid = w.claude(many + json.dumps(user('the last wish')) + '\n' + json.dumps(says('Reached the end.')) + '\n', name='Huge'); del many
    w.claude([user('look at this'), says('Seen it.'), {'type': 'attachment', 'data': 'A' * 9_000_000}], name='Picture'); w.thread('t', 'T'); w.sql('begin')
    for i in range(400): w.db.execute('insert into orchestration_v2_projection_threads values(?,?,?,?,null,null,?)', (f'x{i}', 'shop', f'Thread {i}', iso(i + 5000), '{}')); w.db.execute('insert into orchestration_v2_projection_runs values(?,?,1,?,?,?,?)', (f'x{i}:1', f'x{i}', 'completed', iso(i + 5060), iso(i + 5000), '{}'))
    w.db.commit(); o = w.list(); has(o, 'Reached the end.', 'Seen it.'); t = float(re.search(r'agents: ([\d.]+) s', o)[1]); assert t < 2, f'{t} s'; has(w.read('Huge'), 'the last wish')
@test('broken files: nothing falls over, the rest is still there')
def _():
    w = World(); w.claude(b'\xff\xfe{"type":"us\x00er"\n{"type":"user","message":5}\n[]\nnull\n{"type":"assistant","message":{"content":[{"type":"text"}]}}\n{"type":"assist', name='Damaged'); w.write('.claude/sessions/1.json', '{'); w.write('.claude/sessions/2.json', '[]'); w.thread('a', 'Good one'); w.sql("insert into P_threads values('z','shop','Bad json',?,null,null,'{oops')", iso(5)); w.sql("insert into P_runs values('z:1','z',1,'completed',?,?,'{oops')", iso(9), iso(5)); w.sql("insert into P_turn_items values('q','z','z:1',1,'assistant_message','completed','','{oops')"); o = w.list(); has(o, 'Damaged', 'Good one', 'Bad json'); w.read('Damaged'); w.read('Bad json')
    w = World(); w.write('.t3/userdata/statev2.sqlite', b'not a database' * 99); w.claude([user('x'), says('Fine.')], name='Still here'); has(w.list(), "T3 Code's list of threads can't be read now", 'Still here'); has(World().list(), 'Nothing is running or waiting.')
@test('T3 changed its database: its command answers instead')
def _():
    w = World(); w.project('shop'); w.sql('drop table P_runs'); t = {'threadId': 'a', 'title': 'From the command', 'status': 'running', 'updatedAt': iso(60)}; w.sql('create table orchestration_v2_projection_other(x)'); w.write('list.json', json.dumps([t, {**t, 'threadId': 'b', 'title': 'Stuck asking', 'waitingForInput': True}])); w.write('show.json', json.dumps({'messages': [{'role': 'assistant', 'text': 'Hello from show.', 'createdAt': iso(9)}]}))
    inorder(w.list(), 'Waiting for the user', 'Stuck asking', 'Running', 'From the command'); has(w.read('From the command'), 'Hello from show.')
@test('planted keys never come through')
def _():
    w = World(); all_ = '\n'.join(PLANT); w.thread('a', 'Title ' + PLANT[0], status='running', said=all_); w.item('a', 'user_message', text=all_); w.ask('a', **asks(PLANT[5], PLANT[1])); w.thread('b', 'Commands', status='failed', said=PLANT[11])
    for p in PLANT: w.item('b', 'command_execution', 'failed', input=p, output='error: ' + p); w.item('b', 'command_execution', input='x', output='y' * 30000 + p)
    w.item('b', 'error', 'failed', title=PLANT[8], failure={'message': all_}); w.claude([user(all_), does('1', 'Bash', command=PLANT[5]), gave('1', 'error\n' + all_, True), says(PLANT[11] + '?')], name=PLANT[2]); w.claude([user('x'), does('1', 'Bash', command=PLANT[6])], 'waiting', 'P'); w.thread('c', 'Approve', status='running'); w.ask('c', 'command', prompt=PLANT[3])
    w.shell(60); w.program('tmux', 1, pid=70); w.program('zsh', 70, pid=71, args=['-zsh']); w.program('vite', 71); w.tmux(('%1', 71, 0, '', 'vite'), screen='error\n' + all_); o = w.list(); has(o, '[hidden]'); nokeys(o)
    for i in range(1, 7): r = w.read(str(i)); nokeys(r); assert len(r) < 12000, len(r)
@test('what is no key stays readable')
def _():
    w = World(); t = "TypeError: token is not defined at src/auth/tokenizer.ts:41:7, 2 tokens: 100, commit 0123456789abcdef0123456789abcdef01234567, PWD=/tmp/x, /Users/ann/Projects/Shop2/src/components/LoginFormContainerViewTests.swift"; w.thread('a', 'A', status='failed'); w.item('a', 'command_execution', 'failed', input='x', output=t); has(w.read('1'), 'TypeError: token is not defined at src/auth/tokenizer.ts:41:7, 2 tokens: 100, commit 0123456…', 'PWD=/tmp/x, /Users/ann/Projects/Shop2/src/components/LoginFormContainerViewTests.swift')

def send(w, which, text, yes=True): return w.ronin({'action': 'list'}, {'action': 'reply', 'which': which, 'text': text}, yes=yes)
@test('reply: he says no, so nothing goes out')
def _(): w = World(); w.thread('a', 'Shop'); o = send(w, '1', 'go on', yes=False); has(o, 'asks: Send this to the agent? | To: Shop / shop, T3 Code /  / go on -> refused', 'The user said no.'); assert not w.text('sent') and 'send' not in w.text('t3.log')
@test('reply: the exact text goes to the right thread, and only after a question')
def _():
    w = World(); w.thread('a', 'Shop', ago=100); w.thread('b', 'Garden', ago=900); t = 'go on; $(rm -rf x) "quoted"\nsecond line'; o = send(w, 'garden', t); has(o, 'asks: Send this to the agent? | To: Garden', 'Sent to "Garden"'); assert w.text('sent') == t and w.text('t3.log').strip() == 'thread send --json b -'; has(w.ronin({'action': 'read'}), 'Jobs you handed over last', 'Garden', 'It said last: All done.')
    w = World(); w.thread('a', 'Shop', status='running'); w.ask('a', **asks('Which color?')); has(send(w, '1', 'Red'), 'your text becomes that answer to: Which color?', 'Sent to'); has(send(w, '1', '\x1b\x07 '), 'There is no text to send')
@test('reply: permissions and secrets are the user\'s own, even when he would say yes')
def _():
    w = World(); w.thread('a', 'Shop', status='running'); w.ask('a', 'command', prompt='rm -rf build'); w.thread('b', 'Vault', status='running'); w.item('b', 'secret_request', 'waiting', label='Apple password')
    for n in ['shop', 'vault']: o = send(w, n, 'yes'); has(o, 'Nothing was sent'); hasnt(o, 'asks: ')
    assert not w.text('sent')
@test('reply: in tmux as one paste, but never into a menu or a shell')
def _():
    def pane(screen='> ', status='idle', rows=None): w = World(); w.shell(60); w.program('tmux', 1, pid=70); w.program('zsh', 70, pid=71, args=['-zsh']); w.claude(rows or [user('x'), says('Done.')], status, 'Pane', ppid=71); w.tmux(('%1', 71, 0, '', 'claude'), screen=screen); return w
    w = pane(); has(send(w, '1', 'go on\nplease'), 'asks: Type this in tmux and press Return?', 'Sent to "Pane"'); assert w.text('typed') == 'go on\nplease'; inorder(w.text('tmux.log'), 'load-buffer', 'paste-buffer -p -d', '-t %1', 'send-keys -t %1 Enter')
    w = pane(); has(send(w, '1', 'go on', yes=False), 'The user said no'); assert 'paste' not in w.text('tmux.log')
    for w in [pane('Do you want to proceed?\n❯ 1. Yes\n  2. No'), pane(status='waiting'), pane(status='busy', rows=[user('x'), does('1', 'AskUserQuestion', **asks('Which?', 'A'))])]: has(send(w, '1', '1'), 'Nothing was sent' if w.text('screen') == '> ' else 'nothing was sent'); assert 'paste' not in w.text('tmux.log') and 'Enter' not in w.text('tmux.log')
    w = World(); w.shell(60); w.program('tmux', 1, pid=70); w.program('zsh', 70, pid=71, args=['-zsh']); w.program('ssh', 71); w.tmux(('%1', 71, 0, '', 'ssh')); has(send(w, 'ssh', 'reboot'), 'That pane is a shell'); assert 'paste' not in w.text('tmux.log')
@test('reply: a plain terminal window gets nothing, the clipboard is offered')
def _():
    w = World(); w.claude([user('x'), says('Done.')], name='Plain'); o = send(w, '1', 'go on'); has(o, 'asks: Copy this, so you can paste it?', 'no safe way', 'The text is on the clipboard'); has(send(w, '1', 'go on', yes=False), 'Nothing was sent', "didn't want the text on the clipboard")
@test('one tool instead of two, nothing written to T3 or the sessions')
def _():
    o = subprocess.run([app, '--quiet', '--tools'], capture_output=True, text=True).stdout; has(o, '"name" : "agents"'); hasnt(o, 'code_status'); w = World(); w.thread('a', 'A'); w.claude([user('x'), says('Done.')], name='B'); w.db.close()
    def state(): return {os.path.join(d, f): (os.path.getsize(os.path.join(d, f)), os.stat(os.path.join(d, f)).st_mtime_ns) for r in ['.t3', '.claude'] for d, _, fs in os.walk(w.dir + '/' + r) for f in fs}
    a = state(); w.list(); w.read('1'); assert state() == a, 'something changed'
@test('real programs of this Mac: one started in a terminal of this test is found')
def _():
    # Let go of by this test, or it would count as the work of the agent that runs the tests.
    d = tempfile.mkdtemp(dir=tmp); folder = os.path.join(d, 'pty-folder'); os.makedirs(folder)
    code = """import os, pty, sys, threading, time
if os.fork(): os._exit(0)
os.setsid(); pid, fd = pty.fork()
if pid == 0: os.execv('/bin/zsh', ['zsh', '-f'])
open('../pid', 'w').write(str(pid)); threading.Thread(target=lambda: [os.read(fd, 999) for _ in range(99)], daemon=True).start(); time.sleep(1); os.write(fd, b'sleep 321\\n'); time.sleep(32); os.kill(pid, 9)"""
    subprocess.run([sys.executable, '-c', code], cwd=folder, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL); time.sleep(23)
    o = subprocess.run([app, '--quiet', '--cut', '30000', '--tool', 'agents', '{"action":"list","which":"pty-folder"}'], capture_output=True, text=True, env={**os.environ, 'RONIN_NOTES': d}).stdout; assert '1. sleep (' in o and 'pty-folder' in o and '321' not in o, 'not found'

# Who gets a coding job
def shop(w, **more):
    """A made-up T3 Code with programs in every state."""
    w.project('shop'); M = lambda *l: [{'slug': x, 'name': x.upper(), 'isDefault': i == 1} for i, x in enumerate(l)]
    all = {'claudeAgent': ('claudeAgent', None, 'ready', True, 'authenticated', M('claude-a')), 'claude2': ('claudeAgent', 'Claude 2', 'ready', True, 'authenticated', M('claude-a')), 'antigravity': ('antigravity', 'Antigravity', 'ready', True, 'authenticated', M('gem-x', 'gem-y')),
      'grok': ('grok', 'Grok', 'error', False, 'unknown', M('grok-1')), 'opencode': ('opencode', 'OpenCode', 'ready', True, 'unauthenticated', M('oc')), 'codex': ('codex', 'Codex', 'ready', True, 'authenticated', M('gpt')), 'off': ('codex', 'Switched off', 'ready', True, 'authenticated', M('gpt'))}
    w.write('.t3/userdata/settings.json', json.dumps({'providerInstances': {k: {'driver': v[0], 'enabled': k != 'off', **({'displayName': v[1]} if v[1] else {})} for k, v in all.items()}}))
    for k, v in all.items(): w.write(f'.t3/caches/{k}.json', json.dumps({'status': v[2], 'installed': v[3], 'auth': {'status': v[4]}, 'models': v[5]}))
    w.script('t3', 'case "$2" in list) echo "[]";; start) cat >> "$d/sent"; echo "{\\"threadId\\":\\"n1\\"}";; esac'); return w
def job(w, pick, **a):
    p = subprocess.run([app, '--quiet', '--cut', '30000', '--t3', w.dir + '/t3', '--coding', 'ask', '--yes', '--pick', pick, '--tool', 'code_task', json.dumps({'task': 'Fix it; $(rm -rf x)', 'project': 'shop', **a})], capture_output=True, text=True, timeout=20, env={**os.environ, 'RONIN_AGENTS': w.dir}); return p.stdout
@test('coding job: only programs that are signed in are offered, and the picked one gets it with its usual model')
def _(): w = shop(World()); o = job(w, 'shop|New thread|Antigravity'); has(o, 'Claude 1', 'Claude 2', 'Codex', 'Antigravity | GEM-Y'); hasnt(o, 'Grok', 'OpenCode', 'Switched off', 'own-'); has(w.text('t3.log'), '--provider antigravity --model gem-y'); assert w.text('sent') == 'Fix it; $(rm -rf x)', w.text('sent')
@test('coding job: a name the user said is not asked again')
def _(): w = shop(World()); o = job(w, 'shop|New thread', who='codex'); hasnt(o, 'Who does it?'); has(w.text('t3.log'), '--provider codex --model gpt')
@test('coding job: "Claude" alone asks which one, and offers no other')
def _(): w = shop(World()); o = job(w, 'shop|New thread|Claude 2', who='Claude'); i = o.index('Who does it?'); hasnt(o[i:i + 200].split('Send this')[0], 'Codex', 'Antigravity'); has(w.text('t3.log'), '--provider claude2 --model claude-')
@test('coding job: somebody who is not signed in is said, and nothing is sent')
def _(): w = shop(World()); o = job(w, 'shop|New thread', who='Grok'); has(o, 'Grok is not signed in in T3 Code'); hasnt(w.text('t3.log'), 'start')

@test('coding job: the whole text is shown and asked first, also with "Never ask", and without a yes nothing is sent')
def _():
    w = shop(World()); long = 'Fix it. ' + 'x' * 900 + ' THE-END'
    p = subprocess.run([app, '--quiet', '--cut', '30000', '--t3', w.dir + '/t3', '--coding', 'ask', '--asks', 'never', '--pick', 'shop|New thread|Codex', '--tool', 'code_task', json.dumps({'task': long, 'project': 'shop'})], capture_output=True, text=True, timeout=20, env={**os.environ, 'RONIN_AGENTS': w.dir})
    has(p.stdout, 'Send this to T3 Code?', 'THE-END'); hasnt(w.text('t3.log'), 'start')

def one(t):
    name, f = t; s = time.time()
    try: f(); r = None
    except Exception as e: tb = e.__traceback__.tb_next; r = f'{type(e).__name__} line {tb.tb_lineno if tb else "?"}: {str(e)[:2300]}'
    print('ok   ' if not r else 'FAIL ', f'{name} ({time.time() - s:.0f}s)', *(['|', r] if r else []), flush=True); return not r
if __name__ == '__main__':
    t = time.time(); l = [x for x in tests if not only or any(w in x[0] for w in only)]
    with ThreadPoolExecutor(6) as p: r = list(p.map(one, l))
    shutil.rmtree(tmp, ignore_errors=True); print(f'{sum(r)} of {len(r)} good, {time.time() - t:.0f} s'); sys.exit(0 if all(r) else 1)
