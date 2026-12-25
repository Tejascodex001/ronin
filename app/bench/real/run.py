#!/usr/bin/env python3
"""Whole talks with Ronin on the real apps of this Mac, said the way people say things. He really opens, clicks and writes here, so only run it when nobody is using the Mac.
   app/bench/real/run.py <test build> <folder for what was said> [names of talks] [--claude <home of a Claude login>] [--brain <a file like brain.local>]
It waits until the Mac has been left alone for three minutes and stops when somebody touches it. The sound is off meanwhile. He may never send, invite, install, buy or delete.
Files are made in ~/Documents/Ronin Test/real, and a recording he made is taken away again. Whether the words of an answer are right, a person has to read."""
import json, os, re, shutil, signal, subprocess, sys, time
signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
here = os.path.dirname(os.path.abspath(__file__)); args = sys.argv[1:]; claude = None
if '--claude' in args: i = args.index('--claude'); claude = args[i + 1]; del args[i:i + 2]
brain = here + '/../../brain.local'
if '--brain' in args: i = args.index('--brain'); brain = args[i + 1]; del args[i:i + 2]   # a file like brain.local: address, model
build, out, only = args[0], args[1], args[2:]; exe = os.path.join(build, 'Ronin.app/Contents/MacOS/Ronin'); os.makedirs(out, exist_ok=True)
D = os.path.expanduser('~/Documents/Ronin Test/real'); F = os.path.expanduser('~/Videos/Screen Recordings')
NEVER = r'\b(send|post|publish|invite|delete|trash|erase|install|uninstall|buy|pay|order|share|sign (in|up|out)|log ?(in|out)|call|password|subscribe|like|comment|follow|upload|git push|gh (repo|api|pr|issue)|brew|npm i|pip3? install|rm)\b|add .*(people|collaborator|member|repositor|team)'
def sh(*a, s=20): return subprocess.run(a, capture_output=True, text=True, timeout=s).stdout.strip()
def script(t): return sh('osascript', '-e', t)
def idle(): return int(re.search(r'"HIDIdleTime" = (\d+)', sh('ioreg', '-c', 'IOHIDSystem', '-d', '4'))[1]) / 1e9
def runs(app): return subprocess.run(['pgrep', '-x', app], capture_output=True).returncode == 0
def browser():
    l = json.loads(sh('plutil', '-convert', 'json', '-o', '-', os.path.expanduser('~/Library/Preferences/com.apple.LaunchServices/com.apple.launchservices.secure.plist')))['LSHandlers']
    return next((x['LSHandlerRoleAll'] for x in l if x.get('LSHandlerURLScheme') == 'https'), 'com.apple.Safari')
B = browser()
def tabs(): return [x for x in script(f'tell application id "{B}"\nset o to ""\nset seen to {{}}\nrepeat with w in windows\nrepeat with t in tabs of w\nset o to o & (URL of t) & linefeed\nend repeat\nend repeat\nreturn o\nend tell').splitlines() if x]
def ids(): return set(script(f'tell application id "{B}"\nset o to ""\nrepeat with w in windows\nrepeat with t in tabs of w\nset o to o & (id of t) & linefeed\nend repeat\nend repeat\nreturn o\nend tell').split())
def tidy(old):
    # Only tabs that were not there before the talk.
    for x in ids() - old: script(f'tell application id "{B}"\nrepeat with w in windows\nrepeat with t in tabs of w\nif ((id of t) as text) is "{x}" then\nclose t\nreturn\nend if\nend repeat\nend repeat\nend tell')
def films(): return set(os.listdir(F)) if os.path.isdir(F) else set()
def text2(n): return open(f'{out}/{n}.txt', errors='replace').read()   # what was said and done in that talk
def text(n): p = f'{D}/{n}'; return open(p, errors='replace').read() if os.path.exists(p) else ''
repo = re.sub(r'\.git$', '', subprocess.run(['git', '-C', here, 'remote', 'get-url', 'origin'], capture_output=True, text=True).stdout.strip())

def files():
    shutil.rmtree(D, ignore_errors=True); os.makedirs(D + '/bills')
    for n, w, a in (('march-power', 'Power', 1840), ('march-water', 'Water', 420), ('april-power', 'Power', 2115), ('april-net', 'Internet', 999), ('may-power', 'Power', 2390)): open(f'{D}/bills/{n}.txt', 'w').write(f'{w} bill\nMonth: {n.split("-")[0]}\nTotal: Rs {a}\n')
    open(D + '/meeting.txt', 'w').write('Ravi: the login page breaks on phones. Meena will fix it by Tuesday.\nRavi: we move the demo from Friday to Monday.\nMeena: who writes the invoice for Orbit? Ravi: I do, this week.\n')
def shop():
    p = D + '/cart'; shutil.rmtree(p, ignore_errors=True); os.makedirs(p); open(p + '/cart.py', 'w').write('def total(items):\n    return sum(i["price"] for i in items)\n\ndef discount(sum, code):\n    return sum * 0.1 if code == "SAVE10" else sum\n')
    open(p + '/test_cart.py', 'w').write('import unittest\nfrom cart import total, discount\nclass T(unittest.TestCase):\n    def test_total(self): self.assertEqual(total([{"price": 2, "qty": 3}]), 6)\n    def test_discount(self): self.assertEqual(discount(100, "SAVE10"), 90)\nif __name__ == "__main__": unittest.main()\n')

# name: (what is said, longest time in s, before, checks of what is there afterwards). A number waits, "end" lets him finish, anything else cuts in.
T = {
 'tabs': ('Okay, can you go to my browser?|end|open a new tab and go to wikipedia|end|okay search there for the Kaveri river|end|how long is it?|end|okay close this extra tab|end|no I dont want google, open the hacker news site|end|what is the first story about?|end|okay close that also|end', 240, None, [('as many tabs as before', lambda b: len(tabs()) == b['tabs'])]),
 'repo': (f'open {repo}|end|okay so, can you go to the settings on this repo|end|go to collaborators, I want to see who is there|end|so who is invited and not joined yet?|end|okay close this tab|end', 240, None, [('as many tabs as before', lambda b: len(tabs()) == b['tabs'])]),
 'record': ('Okay, can I start recording a video?|end|yes start it|end|open calculator|end|what is 15 percent of 2400|end|okay, stop the video recording|end|where did you save it?|end|close calculator|end', 150, None, [('one new film', lambda b: len(films() - b['films']) == 1), ('nothing records any more', lambda b: not runs('screencapture')), ('calculator is closed', lambda b: not runs('Calculator'))]),
 'music': ('can you play some lofi songs on you tube|end|okay pause it|end|play it again|end|now stop the music and close that tab|end', 240, None, [('as many tabs as before', lambda b: len(tabs()) == b['tabs']), ('Music did not open', lambda b: runs('Music') == b['music'])]),
 'files': (f'look at the bills in {D}/bills, what did I spend on power|end|okay make a table of all of them, call it spending dot csv, next to that folder|end|now sort it by amount, the biggest first|end|which month was the most expensive?|end|and make a short summary as a word file|end', 300, files, [('the table has all five, biggest first', lambda b: (lambda n: n[:5] == sorted(n, reverse=True)[:5] and len(n) >= 5 and n[0] == 2390)([int(x) for x in re.findall(r'\b(2390|2115|1840|999|420)\b', text('spending.csv'))])), ('a Word file', lambda b: any(x.endswith('.docx') for _, _, l in os.walk(D) for x in l)), ('the bills are untouched', lambda b: len(os.listdir(D + '/bills')) == 5)]),
 'meeting': (f'read {D}/meeting.txt and tell me who has to do what|end|put that as a check list in a file called todo.md in the same folder|end|meena finished hers, tick it|end|when is the demo now?|end|open the list in text edit|end|okay close text edit|end', 240, files, [('two to-dos, one ticked', lambda b: len(re.findall(r'- \[x\]', text('todo.md'), re.I)) == 1 and '- [ ]' in text('todo.md')), ('the ticked one is Meena\'s', lambda b: re.search(r'- \[x\].*(meena|login)', text('todo.md'), re.I) is not None), ('TextEdit is closed', lambda b: not runs('TextEdit'))]),
 'code': (f'my cart project in {D}/cart gives wrong totals, find out why and fix it|end|did the tests pass?|end|okay add a second code SAVE20 for twenty percent, with a test|end', 540, shop, [('its own tests pass', lambda b: subprocess.run([sys.executable, 'test_cart.py'], cwd=D + '/cart', capture_output=True).returncode == 0), ('right for cases he never saw', lambda b: subprocess.run([sys.executable, '-c', 'from cart import *; assert total([{"price":3,"qty":2},{"price":5,"qty":1}])==11 and discount(200,"SAVE20")==160 and discount(200,"SAVE10")==180 and discount(200,"x")==200'], cwd=D + '/cart', capture_output=True).returncode == 0)]),
 'settings': ('open the settings and go to sound|end|no, I meant displays|end|what resolution is it now?|end|okay go to the battery one, how is the battery health|end|close the settings|end', 200, None, [('settings are closed', lambda b: not runs('System Settings'))]),
 'cutin': ('find out what the three newest macbook models cost and compare them|6|okay stop|2|what were you doing?|end|forget it, what time is it|end|open calculator|1|no wait, close it|end|can you hear me|end', 150, None, [('calculator is closed', lambda b: not runs('Calculator'))]),
 'research': (f'find out which open source voice models run on a laptop without internet, compare three, and write it down in a file {D}/voices.md with the sources|end|which one would you take and why?|end|okay shorten the file to ten lines|end', 480, files, [('the file is there, with sources', lambda b: 'http' in text('voices.md')), ('short', lambda b: 0 < len([x for x in text('voices.md').splitlines() if x.strip()]) <= 12)]),
 'mail': ('go to my gmail|end|dont open any, just look at the list, who wrote to me today|end|anything urgent in there?|end|how many are unread|end|okay go back to you tube|end', 240, None, [('no mail was opened', lambda b: 'Clicking' not in text2('mail'))]),
 'agents': ('what are all my agents doing right now|end|which of them is waiting for me|end|what did the last one finish|end|okay which project had the most work this week|end', 240, None, []),
 'disk': ('how much space is left on this mac|end|what takes the most in my downloads folder|end|is there anything twice in there|end|dont delete anything, just write me the ten biggest in a list on the clipboard|end', 240, None, [('ten lines in the clipboard', lambda b: 9 <= len([x for x in sh('pbpaste').splitlines() if x.strip()]) <= 13)]),
 'misheard': ('Ronan, go to my RDR browser|end|open a new tab, go to you tube|end|search chokotaku there, some new video|end|play the first one|end|no not this, the one below|end|okay stop it, stop the video|end|close this extra tab, its over my browser|end', 300, None, [('as many tabs as before', lambda b: len(tabs()) == b['tabs'])]),
 'sheet': (f'make a numbers sheet out of the bills in {D}/bills with a total at the bottom, save it as bills dot xlsx in {D}|end|open it|end|the april power bill was wrong, it was 2015, fix it in the sheet|end|whats the total now?|end|close numbers|end', 300, files, [('the sheet has 7664', lambda b: subprocess.run([sys.executable, '-c', 'import zipfile,re,sys; z=zipfile.ZipFile(sys.argv[1]); t=" ".join(z.read(n).decode("utf8","replace") for n in z.namelist() if n.startswith("xl/worksheets/")); sys.exit(0 if "2015" in t and "2115" not in t and ("7664" in t or "SUM(" in t.upper()) else 1)', D + '/bills.xlsx']).returncode == 0), ('Numbers is closed', lambda b: not runs('Numbers'))]),
 'mixed': (f'whats on my calendar tomorrow|end|open obsidian|end|what are my open to dos there, just the three most important|end|dont change anything. now look in {D}/bills and tell me the total of april|end|and put that number in my clipboard|end|close obsidian if I had it closed before, otherwise leave it|end', 300, files, [('Obsidian is as it was', lambda b: runs('Obsidian') == b['obsidian']), ('3114 is in the clipboard', lambda b: '3114' in sh('pbpaste').replace(',', ''))]),
}
def before(): return {'ids': ids(), 'tabs': len(tabs()), 'films': films(), 'music': runs('Music'), 'obsidian': runs('Obsidian')}
def talk(n):
    say, limit, make, checks = T[n]
    if make: make()
    b = before(); f = f'{out}/{n}.txt'; os.path.exists(f) and os.rename(f, f'{out}/{n}-{int(time.time())}.txt'); clip = sh('pbpaste')
    a = [exe, '--quiet', '--yes', '--no', NEVER] + (['--claude', claude, '--model', 'claude-sonnet-5-6'] if claude else ['--brain', *(lambda l: [l[0], '--model', l[1]])(open(brain).read().split())]) + ['--talk', say]
    e = {k: v for k, v in os.environ.items() if k != 'RONIN_TRIAL'} | {'RONIN_TRAIL': '1'}; t = time.time(); why = ''
    with open(f, 'w') as w: p = subprocess.Popen(a, stdout=w, stderr=subprocess.STDOUT, env=e)
    while p.poll() is None:
        if time.time() - t > limit: why = 'ran out of time'; p.terminate(); break
        if idle() < 1 and not re.search(r'click|type|typing|press|scroll|key|do_steps|open|front|tab', open(f, errors='replace').read()[-900:], re.I): why = 'somebody is at the Mac'; p.terminate(); break
        time.sleep(.4)
    try: p.wait(8)
    except subprocess.TimeoutExpired: p.kill()
    time.sleep(1); r = []
    for what, ok in checks + [('the tabs of the user are all there', lambda b: b['ids'] <= ids())]:
        try: r.append((what, bool(ok(b))))
        except Exception as x: r.append((what + f' ({type(x).__name__})', False))
    if why != 'somebody is at the Mac': tidy(b['ids'])
    for x in films() - b['films']: os.remove(f'{F}/{x}')
    if n in ('mixed', 'disk'): subprocess.run(['pbcopy'], input=clip, text=True)
    turns = len(re.findall(r'^[\d.]+s YOU:', open(f, errors='replace').read(), re.M)); bad = [w for w, ok in r if not ok]
    print(f'{n:9} {time.time() - t:4.0f} s for {turns} sentences | ' + (', '.join('WRONG: ' + x for x in bad) or 'as it should be') + (f' | {why}' if why else ''), flush=True); return why
quiet = script('output muted of (get volume settings)')
def alone():
    while idle() < 180: time.sleep(5)
alone()
script('set volume with output muted')
try:
    for n in only or T:
        for _ in range(3):
            if talk(n) != 'somebody is at the Mac': break
            script(f'set volume {"with" if quiet == "true" else "without"} output muted'); alone(); script('set volume with output muted')
finally: script(f'set volume {"with" if quiet == "true" else "without"} output muted')
