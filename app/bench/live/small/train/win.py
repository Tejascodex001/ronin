"""An open model makes up windows and what people say in front of them, then solves its own commands again without seeing the answers. Only where both agree one is kept.
WRITER=<address> win.py <out.jsonl> <from> <to>   windows from..to, AT_ONCE at a time; goes on where it stopped"""
import json, os, re, sys, random, time, urllib.request
from concurrent.futures import ThreadPoolExecutor; 
# WRITER=<address> asks an open model without a key; without it, the DeepSeek address in brain.local (line 1 address, 2 model, 3 key)
if os.environ.get("WRITER"): URL, MODEL, KEY = os.environ["WRITER"], "", ""
else: URL, MODEL, KEY = ([l.strip() for l in open(os.environ["BRAIN"]).read().strip().split("\n")] + ["", ""])[:3]
def ask(p, heat, n=3000):
    b = {"messages": [{"role": "user", "content": p}], "max_tokens": n, "temperature": heat, "top_p": .95, "chat_template_kwargs": {"enable_thinking": False, "thinking": False}}
    if MODEL: b |= {"model": MODEL, "reasoning_effort": "none"}
    h = {"Content-Type": "application/json", **({"Authorization": "Bearer " + KEY} if KEY else {})}
    for k in range(3):
        try: return json.load(urllib.request.urlopen(urllib.request.Request(URL.rstrip("/") + "/chat/completions", json.dumps(b).encode(), h), timeout=300))["choices"][0]["message"]["content"] or ''
        except Exception as e: err = e; time.sleep(3)
    print('lost', repr(err)[:120], flush=True); return ''
APPS = "a mail program;a chat app;a web shop, one product;a web shop, list of results;a web shop, the cart;a calendar, one week;a to-do app;a notes app;a spreadsheet with a small table;a slide editor;a letter in a word processor;a file manager;a photo library;a photo editor;a music player;a video site;a news site;a weather page;a map with places;a train ticket page;a flight search with results;a hotel booking page;a bank account overview;an invoice list;an expense claim form;a tax form;a sign-up form;a hospital appointment page;a school timetable;a code editor;a terminal window;a list of code changes to review;an issue list of a software project;a customer list of a small firm;a help desk with tickets;a time sheet;a warehouse stock list;a recipe page;a fitness diary;a language course;a library catalogue;a football results page;a job board;a rental flat listing;a car listing;a dashboard with sales numbers;system settings, sound;system settings, network;a printer dialog;a save dialog;a video call;a visa form;a doctor's new patient form;a delivery address form;a leave request form;an insurance claim form;a farm subsidy form;a school admission form;a new contact form;a job application form;a hotel booking form;a podcast app;a drawing program;a 3D program;a video cutting program;a password-free login page;a forum thread;an encyclopedia article;a price comparison;a delivery tracking page;a restaurant menu page;an event page with tickets;a survey;a family tree program;a budget planner;a garden planner;a translation page;an online course with lessons;a contacts app;a reminders app;a scanner app;a backup program;a download list;an app store page;a game menu;a radio app;a phone bill;an insurance page;a museum page;a wedding guest list;a team planner board;a reading list;a poll for a meeting date;a shift plan;a parking page;a donation page;a clinic queue".split(';')
WHO = ["short and plain", "loose and spoken, with a filler word now and then", "Indian English, casual", "a non-native speaker with small grammar mistakes", "polite full sentences", "in a hurry, very short", "an older person who explains a bit much", "a teenager"]
ROLES = 'button|link|text box|row|tab|checkbox|menu button|option'
def make_window(k):
    r = random.Random(k); app = APPS[k % len(APPS)]; size = r.choice([10, 18, 28, 40])
    t = ask(f"""Make up what a screen reader would list for one computer window: {app} (variant {k}). People, places, products and numbers are invented and varied, from many countries; no famous brands. English.
One thing per line, in the order they stand on the screen, about {size} lines. The first line is: App: <name of the app> (in front), window "<title>"
Then lines of these kinds:
button "Save"
link "Read more"
text box "Search" (empty)      or      text box "Title": Trip to Porto
row "Ana Costa · Hotel in Goa · 9:00"      (one item of a list: its parts with · between them)
tab "Details"
checkbox "Remember me" (off)
menu button "Size": Medium
Plain text without a word in front for headings, paragraphs, prices, numbers and hints.
If rows have small buttons of their own, their name says whose they are: button "Delete Ana Costa".
No line twice, no two things with the same name. Between 4 and 12 rows if it is a list. Write only the lines.""", 1.0, 1800)
    L = [x.strip() for x in t.strip().splitlines() if x.strip() and not x.startswith('```')]
    if len(L) < 7 or not L[0].startswith('App: '): return None
    n = 0; out = [L[0]]; names = {}
    for x in L[1:]:
        x = re.sub(r'^(?:[-*]|\d+[.)]|\[\d+\])\s*', '', x)
        m = re.match(rf'({ROLES}) "([^"]+)"', x)
        if m:
            key = f'{m[1]} {m[2]}'
            if key.lower() in names: return None
            n += 1; names[key.lower()] = n; out.append(f'[{n}] {x}')
        else: out.append(x)
    return (app, '\n'.join(out), names) if n >= 5 and not re.search(r"Hiro Tanaka|Kavya Rao|Farid Khan|Birk|Hallmann|Post practice|Team planner", t) else None   # the test windows stay unseen
RULES = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'rules.txt')).read()
def commands(k, w):
    r = random.Random(k + 7); app, scr, _ = w; form = scr.count('text box "') + scr.count('menu button "') + scr.count('checkbox "') >= 4
    t = ask(RULES + f"""
In "what" stands the kind and the full name exactly as in the list, without the number, as in "row Ana · Hotel in Goa · 9:00" or "button Print".

The window now:
{scr}

Write 24 things that somebody in front of this window says to the assistant, each with the right answer. The way of speaking: {r.choice(WHO)}. Very different from each other; people describe things loosely, by a part of the name or by what it does ("the one about the hotel", "tick that off", "take me to the settings"), not by reading the full name.
7 are questions this window answers: a fact, a number, a name, yes or no, how many (only when it is easy to count). "text" holds the fact.
1 is a question about something that is not in this window at all: "do" is "answer", "text" says in a few words that it isn't here.
7 are one small step: "do" is "click". Only when it is clear which thing is meant.
2 ask where something is or how to do something here: "do" is "show".
3 are jobs: "do" is "job". Words to write to somebody, a sum or a comparison, something on the web or in another app, a reminder.
1 is scrolling up or down in some words. 1 is words to type at the cursor, only if the window has a text box: "do" is "type".
{"5" if form else "1 or 2, only if the window has text boxes, menu buttons or checkboxes: these"} say what belongs into the boxes: "do" is "fill". Mostly two to four things in one sentence, in any order and loosely named ("it's for Ana Costa, she comes on the ninth, two adults"), one with a correction in the middle ("no wait, make it three"). "fields" like [{{"what":"text box Name","value":"Ana Costa"}}].
2 are not for the assistant: "do" is "quiet". Said to family, to colleagues, or on the phone; not about this window.
One per line as JSON, nothing else: {{"q":"what they say","a":{{"do":..}}}}""", 0.9, 2600)
    out = []
    for x in t.splitlines():
        try: o = json.loads(x.strip().rstrip(','))
        except Exception: continue
        if isinstance(o, dict) and isinstance(o.get('q'), str) and isinstance(o.get('a'), dict): out.append((o['q'].strip(), o['a']))
    return out
def solve(w, qs):
    t = ask(RULES + f"""
In "what" stands the kind and the full name exactly as in the list, without the number, as in "button Print".

The window now:
{w[1]}

Here are {len(qs)} separate things the user said, each on its own. Give the right answer for each. If two answers would be about equally right, or it isn't clear which thing is meant, write {{"do":"unclear"}}.
""" + '\n'.join(f'{i+1}. {q}' for i, q in enumerate(qs)) + '\n\nOne line each: the number, a tab, the JSON. Nothing else.', 0.0, 2600)
    got = {}
    for x in t.splitlines():
        m = re.match(r'\s*(\d+)[.)]?\s*(\{.*\})', x)
        if m:
            try: got[int(m[1])] = json.loads(m[2])
            except Exception: pass
    return got
def words(s): return set(re.findall(r'[a-z0-9]+', str(s).lower()))
def agree(w, a, b):
    if a.get('do') != b.get('do'): return False
    d = a['do']
    if d in ('click', 'show'): return str(a.get('what', '')).replace('"', '').lower() in w[2] and str(a['what']).replace('"', '').lower() == str(b.get('what', '')).replace('"', '').lower() and (d == 'click' or bool(a.get('text')))
    if d == 'answer':
        A, B = str(a.get('text', '')), str(b.get('text', '')); num = lambda s: set(re.findall(r'\d+(?:[.,:]\d+)*', s)); x, y = words(A), words(B); yes = lambda s: re.match(r'(yes|no)\b', s.lower())
        if not A or len(A) > 200 or num(A) != num(B) or not num(A) <= num(w[1]) | {str(i) for i in range(13)}: return False
        if yes(A) and yes(B) and yes(A)[1] != yes(B)[1]: return False
        return len(x & y) >= .4 * min(len(x), len(y))
    if d == 'fill':
        def f(o): return {str(x.get('what', '')).replace('"', '').lower(): ' '.join(re.findall(r'[a-z0-9@.]+', str(x.get('value', '')).lower())) for x in o.get('fields') or [] if isinstance(x, dict)}
        A, B = f(a), f(b); return bool(A) and A == B and all(k in w[2] and k.split(' ')[0] in ('text', 'menu', 'checkbox', 'option') and v for k, v in A.items())
    if d == 'scroll': return a.get('text') in ('up', 'down') and a.get('text') == b.get('text')
    if d == 'type': return bool(a.get('text')) and words(a['text']) == words(b.get('text', ''))
    return d in ('job', 'quiet', 'stop') and (d != 'job' or bool(a.get('text')))
def one(k):
    try:
        w = make_window(k)
        if not w: return k, None
        c = commands(k, w)
        if len(c) < 8: return k, None
        s = solve(w, [q for q, _ in c]); keep = [[q, {x: v for x, v in a.items() if x in ('do', 'what', 'text', 'fields')}] for i, (q, a) in enumerate(c) if agree(w, a, s.get(i + 1, {}))]
        return k, {'k': k, 'app': w[0], 'screen': w[1], 'asked': len(c), 'keep': keep, 'lost': [[q, a, s.get(i + 1)] for i, (q, a) in enumerate(c) if not agree(w, a, s.get(i + 1, {}))]}
    except Exception as e: print('lost', k, repr(e)[:100], flush=True); return k, None
if __name__ == '__main__':
    out, a, z = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]); done = {json.loads(l)['k'] for l in open(out)} if os.path.exists(out) else set(); t0 = time.time(); n = 0
    with ThreadPoolExecutor(int(os.environ.get('AT_ONCE', 2))) as ex, open(out, 'a') as f:
        for k, r in ex.map(one, [k for k in range(a, z) if k not in done]):
            if r: f.write(json.dumps(r, ensure_ascii=False) + '\n'); f.flush(); n += len(r['keep'])
            print(k, 'nothing' if not r else f"{len(r['keep'])} of {r['asked']}", f'| {n} examples, {time.time()-t0:.0f} s', flush=True)
