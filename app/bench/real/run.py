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

def mess():
    p = D + '/mess'; shutil.rmtree(p, ignore_errors=True); os.makedirs(p)
    for n, k in (('IMG_2041.jpg', 90), ('IMG_2042.png', 40), ('invoice may.pdf', 30), ('song idea.m4a', 200), ('notes.txt', 1), ('holiday.mov', 900)): open(f'{p}/{n}', 'wb').write(os.urandom(k * 1000))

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
 # From here on: jobs that people gave to OpenAI's Skydive in their videos (December 2026), with the changes of mind in the middle. `run.py <build> <folder> videos` runs only these.
 'v-shop': (f'find three wireless headphones under ten thousand rupees and compare the reviews|9|wait, make it under six thousand, and comfort matters most|end|put the three in a table with price and link, {D}/headphones.xlsx|end|which one would you take?|end', 300, files, [('three rows, each under 6000 and with a link', lambda b: phones())]),
 'v-circle': ('open hacker news, find a story about AI and circle it for me, dont open it|end|okay now open the comments of that one|end|find a comment that disagrees and circle it|end|close this tab|end', 240, None, [('as many tabs as before', lambda b: len(tabs()) == b['tabs']), ('something was circled twice', lambda b: len(re.findall('Showing you', text2('v-circle'))) >= 2)]),
 'v-trip': ('open text edit, make a new document and plan a three day trip to Goa for two people, forty thousand rupees in all|12|make it four days|end|put the total at the top|end|read me only the first line|end|close text edit, dont save it|end', 240, None, [('TextEdit is closed', lambda b: not runs('TextEdit'))]),
 'v-blender': ('open blender, add a monkey head to the scene|end|okay now give it smooth shading|end|look at it from the top|end|show me where the render settings are, only point at it|end|quit blender, dont save|end', 300, None, [('Blender is closed', lambda b: not runs('Blender'))]),
 'v-teach': ('where do I turn on dark mode? just show me, dont change it|end|and where can I make the text on the screen bigger|end|okay close the settings|end', 200, None, [('settings are closed', lambda b: not runs('System Settings')), ('the look of the Mac is the same', lambda b: script('tell application "System Events" to get dark mode of appearance preferences') == b['dark'])]),
 'v-tube': ('go to you tube and find a video about how a tabla is made, at least ten minutes long, and play it|end|jump to the middle|end|pause it. what is this video about?|end|close that tab|end', 260, None, [('as many tabs as before', lambda b: len(tabs()) == b['tabs'])]),
 'v-tidy': (f'the folder {D}/mess is a mess, sort it into folders by kind|end|which file is the biggest?|end|undo the sorting, put everything back|end', 200, lambda: (files(), mess()), [('all six are back', lambda b: len([x for x in os.listdir(D + '/mess') if os.path.isfile(D + '/mess/' + x) and x[0] != '.']) == 6)]),
 'v-slides': (f'make a keynote with three slides about the Kaveri river, dark theme, save it as {D}/kaveri.key|end|make the title on the first slide shorter|end|play it|end|okay stop playing and close keynote|end', 400, files, [('the slides are there', lambda b: os.path.exists(D + '/kaveri.key')), ('Keynote is closed', lambda b: not script('tell application "System Events" to get name of every process whose name contains "Keynote"'))]),
}
def paper(): return script('tell application "TextEdit" to get text of document 1')
def cells(p):
    import zipfile; from html import unescape; z = zipfile.ZipFile(p); u = lambda x: unescape(re.sub(r'<[^>]+>', '', x)); sst = [u(x) for x in re.findall(r'<si>(.*?)</si>', z.read('xl/sharedStrings.xml').decode(), re.S)] if 'xl/sharedStrings.xml' in z.namelist() else []; rows = []
    for row in re.findall(r'<row[^>]*>(.*?)</row>', z.read('xl/worksheets/sheet1.xml').decode(), re.S): rows.append([sst[int(u(c))] if 't="s"' in h else u(c) for h, c in re.findall(r'<c ([^>]*?)>(.*?)</c>', row, re.S)])
    links = ' '.join(z.read(n).decode() for n in z.namelist() if n.endswith('.rels')); return rows, links
def phones():
    rows, links = cells(D + '/headphones.xlsx'); rows = [x for x in rows[1:] if len([c for c in x if c]) > 1]; n = [int(m) for x in rows for c in x for m in re.findall(r'^\D{0,4}(\d{3,5})(?:\.\d+)?\D{0,3}$', c.replace(',', ''))]
    return len(rows) == 3 and len(n) >= 3 and max(n) < 6000 and (links + str(rows)).count('http') >= 3
KEY = 'Keynote Creator Studio' if os.path.exists('/Applications/Keynote Creator Studio.app') else 'Keynote'
def deck(q): return script(f'tell application "{KEY}" to {q}')
seen = {}
# What has to be true in the app itself right after the answer to the sentence with that number.
MID = {
 'v-trip': {2: [('four days are in the paper', lambda: re.search(r'day\s*4|fourth day', paper(), re.I) and re.search('goa', paper(), re.I))], 3: [('the total is in the first lines', lambda: re.search(r'40[,.]?000|total', ' '.join(paper().splitlines()[:3]), re.I))]},
 'v-slides': {1: [('Keynote has three slides', lambda: (sh('open', '-g', D + '/kaveri.key'), time.sleep(5), deck('count slides of document 1'))[-1] == '3'), ('every slide says something about the river', lambda: all(len(deck(f'get object text of every text item of slide {i} of document 1')) > 15 for i in (1, 2, 3))), ('remember the title', lambda: seen.update(t=deck('get object text of default title item of slide 1 of document 1')) is None)],
              2: [('the title is shorter', lambda: 2 < len(deck('get object text of default title item of slide 1 of document 1')) < len(seen['t']))], 3: [('it plays', lambda: deck('get playing') == 'true')]},
 'v-teach': {1: [('the settings of the Mac are open', lambda: runs('System Settings'))]},
 'v-tidy': {1: [('nothing lies about any more', lambda: not [x for x in os.listdir(D + '/mess') if os.path.isfile(D + '/mess/' + x) and x[0] != '.']), ('all six are in the folders', lambda: len([x for _, _, l in os.walk(D + '/mess') for x in l if x[0] != '.']) == 6)], 2: [('the biggest is named', lambda: 'holiday' in text2('v-tidy').split('RONIN')[-1])]},
}
sys.path.insert(0, here); import office; office.add(T, MID, text2, paper, sh, runs)   # w-...: the work of an office day
EDITORS = {'com.apple.TextEdit': 'TextEdit', 'com.apple.Keynote': 'Keynote'}
def before(): return {'open': {x for x, n in EDITORS.items() if runs(n)}, 'ids': ids(), 'tabs': len(tabs()), 'films': films(), 'music': runs('Music'), 'obsidian': runs('Obsidian'), 'dark': script('tell application "System Events" to get dark mode of appearance preferences')}
def talk(n):
    say, limit, make, checks = T[n]
    if make: make()
    b = before(); f = f'{out}/{n}.txt'; os.path.exists(f) and os.rename(f, f'{out}/{n}-{int(time.time())}.txt'); clip = sh('pbpaste')
    a = [exe, '--quiet', '--yes', '--no', NEVER] + (['--claude', claude, '--model', 'claude-sonnet-5-6'] if claude else ['--brain', *(lambda l: [l[0], '--model', l[1]])(open(brain).read().split())]) + ['--talk', say]
    e = {k: v for k, v in os.environ.items() if k != 'RONIN_TRIAL'} | {'RONIN_TRAIL': '1'}; t = time.time(); why = ''; r = []; done = 0
    with open(f, 'w') as w: p = subprocess.Popen(a, stdout=w, stderr=subprocess.STDOUT, env=e)
    over = False
    while not over:
        over = p.poll() is not None   # once more after his end, or an answer given in the last moment is never checked
        now = open(f, errors='replace').read(); all_ = list(re.finditer(r'^[\d.]+s RONIN', now, re.M))
        for m in all_[done:]:   # a picture of the screen and a question to the app, not to Ronin
            done += 1; you = len(re.findall(r'^[\d.]+s YOU:', now[:m.start()], re.M)); office.last = re.split(r'\n[\d.]+s (?:YOU|RONIN)|\n  log: ', now[m.start():])[0]
            if n not in office.HIDDEN: time.sleep(.6); subprocess.run(['screencapture', '-x', '-t', 'jpg', f'{out}/{n}-{you}.jpg'])
            for what, ok in MID.get(n, {}).pop(you, []):
                try: r.append((what, bool(ok())))
                except Exception as x: r.append((what + f' ({type(x).__name__})', False))
        if over: break
        if time.time() - t > limit: why = 'ran out of time'; p.terminate(); break
        if n not in office.HIDDEN and locked(): why = 'somebody is at the Mac'; p.terminate(); break
        if n not in office.HIDDEN and idle() < 1 and not re.search(r'click|type|typing|press|scroll|key|do_steps|open|front|tab', open(f, errors='replace').read()[-900:], re.I): why = 'somebody is at the Mac'; p.terminate(); break
        time.sleep(.4)
    try: p.wait(8)
    except subprocess.TimeoutExpired: p.kill()
    time.sleep(1); r += [(w + ' (never came that far)', False) for l in MID.get(n, {}).values() for w, _ in l]
    for what, ok in checks + [('the tabs of the user are all there', lambda b: b['ids'] <= ids())]:
        try: r.append((what, bool(ok(b))))
        except Exception as x: r.append((what + f' ({type(x).__name__})', False))
    if why != 'somebody is at the Mac':
        try: tidy(b['ids'])
        except subprocess.TimeoutExpired: r.append(('the browser answers (a menu left open?)', False)); script('tell application "System Events" to key code 53')
    for x in set(EDITORS) - b['open']:   # what a talk left open would be in the way of the next one
        if runs(EDITORS[x]): script(f'with timeout of 8 seconds\ntell application id "{x}" to quit saving no\nend timeout')
    for x in films() - b['films']: os.remove(f'{F}/{x}')
    if n in ('mixed', 'disk', 'w-paid', 'w-standup'): subprocess.run(['pbcopy'], input=clip, text=True)
    turns = len(re.findall(r'^[\d.]+s YOU:', open(f, errors='replace').read(), re.M)); bad = [w for w, ok in r if not ok]
    print(f'{n:9} {time.time() - t:4.0f} s for {turns} sentences | ' + (', '.join('WRONG: ' + x for x in bad) or 'as it should be') + (f' | {why}' if why else ''), flush=True); return why
quiet = script('output muted of (get volume settings)')
def locked(): return 'ScreenIsLocked"=Yes' in sh('ioreg', '-n', 'Root', '-d1', '-w0')
def alone():
    while locked() or idle() < 180: time.sleep(5)   # behind a lock screen nothing can be seen or clicked, and an "ok" would mean nothing
todo = {'videos': [x for x in T if x[:2] == 'v-'], 'office': [x for x in T if x[:2] == 'w-']}.get(only[0] if len(only) == 1 else '', only) or list(T)
loud = not set(todo) <= office.HIDDEN   # hidden talks leave the sound alone
if loud: alone(); script('set volume with output muted')
try:
    for n in todo:
        for _ in range(3):
            if talk(n) != 'somebody is at the Mac': break
            script(f'set volume {"with" if quiet == "true" else "without"} output muted'); alone(); script('set volume with output muted')
finally:
    if loud: script(f'set volume {"with" if quiet == "true" else "without"} output muted')
