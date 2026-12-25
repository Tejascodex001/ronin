#!/usr/bin/env python3
"""Adding accounts, with pretend programs and a throwaway folder. No real account is touched and no browser opens.
   app/bench/providers/logins.py <test build>"""
import json, os, re, stat, subprocess, sys, tempfile
exe = os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin'); tmp = tempfile.mkdtemp(prefix='ronin-logins-'); n = bad = 0
FAKE = '''#!/usr/bin/env python3
import json, os, sys
k = '%s'; d = os.environ.get('CLAUDE_CONFIG_DIR' if k == 'claude' else 'CODEX_HOME'); a = sys.argv[1:]; f = (d or '%s') + '/signed'
if a[-1] == 'status':
    ok = os.path.exists(f); print(json.dumps({'loggedIn': ok, 'email': 'a@example.com'}) if k == 'claude' else 'x'); sys.exit(0 if ok or k == 'claude' else 1)
if a[-1] == 'logout': open('%s/left', 'a').write(os.path.basename(d) + '\\n'); sys.exit(0)
if a[-1] == 'login':
    print('If the browser did not open, visit:\\nhttps://claude.ai/oauth/authorize?code=true&x=1' if k == 'claude' else 'https://auth.openai.com/oauth/authorize?x=1', flush=True)
    c = sys.stdin.readline().strip()
    if c == 'good': open(f, 'w').write('1'); sys.exit(0)
    sys.exit(1)
'''
def make(kind):
    p = f'{tmp}/{kind}'; open(p, 'w').write(FAKE % (kind, tmp + '/none', tmp)); os.chmod(p, 0o755); return p
cl, cx = make('claude'), make('codex'); home = tmp + '/home'; os.mkdir(home)
def ronin(*a): return subprocess.run([exe, '--quiet', '--claude-exe', cl, '--codex-exe', cx, *a], capture_output=True, text=True, timeout=40, env={**os.environ, 'RONIN_LOGINS': home}).stdout
def saved(): p = home + '/logins.json'; return json.load(open(p)) if os.path.exists(p) else []
def folders(): p = home + '/logins'; return sorted(os.listdir(p)) if os.path.isdir(p) else []
def check(what, ok, seen=''):
    global n, bad; n += 1; bad += not ok; print('ok  ' if ok else 'BAD ', what, '' if ok else f'\n      {seen}')
o = ronin('--login', 'claude', '--name', 'Work', '--code', 'good', '--accounts-list'); check('a Claude account is added', 'Work added' in o and '| Work | in' in o, o)
check('and can be used as a brain at once', re.search(r'brains:.*(Work|Claude)', o), o)
check('its folder is only for you', folders() and stat.S_IMODE(os.stat(home + '/logins/' + folders()[0]).st_mode) == 0o700, folders()); check('the list too', stat.S_IMODE(os.stat(home + '/logins.json').st_mode) == 0o600)
o = ronin('--login', 'codex', '--code', 'good', '--accounts-list'); check('a ChatGPT account without a name gets one', re.search(r'ChatGPT \d+ added', o) and re.search(r'codex \| ChatGPT \d+ \| in', o), o)
check('Claude is still there after a restart', '| Work | in' in o, o); check('two accounts, two folders', len(saved()) == len(folders()) == 2, (saved(), folders()))
o = ronin('--login', 'claude', '--name', 'Bad', '--code', 'wrong', '--accounts-list'); check('a failed sign-in adds nothing', "isn't signed in" in o and 'Bad |' not in o and len(folders()) == 2, (o, folders()))
o = ronin('--login', 'claude', '--name', 'Stopped', '--stop'); check('so does a cancelled one', 'login: none' in o and len(folders()) == 2 and len(saved()) == 2, (o, folders()))
own = tmp + '/mine'; os.mkdir(own); open(own + '/keep', 'w').write('x'); l = saved(); l.append({'id': 'own-mine', 'kind': 'claude', 'name': 'Mine', 'home': own, 'made': False}); json.dump(l, open(home + '/logins.json', 'w'))
o = ronin('--drop', 'Mine'); check('a folder of yours is only taken off the list', 'dropped' in o and os.path.exists(own + '/keep') and len(saved()) == 2, o)
l = saved(); l.append({'id': 'x', 'kind': 'claude', 'name': 'Trick', 'home': home + '/logins/../../mine', 'made': True}); json.dump(l, open(home + '/logins.json', 'w'))
o = ronin('--drop', 'Trick'); check('a folder elsewhere is never deleted', os.path.exists(own + '/keep'), o)
o = ronin('--drop', 'Work'); check('removing signs out and deletes the folder', len(folders()) == 1 and os.path.exists(tmp + '/left'), (o, folders()))
print(f'{n - bad} of {n} fine'); subprocess.run(['rm', '-r', tmp]); sys.exit(bad > 0)
