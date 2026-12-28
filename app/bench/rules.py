#!/usr/bin/env python3
"""How much of the program is about one app or site? Run for every version: the numbers for things only some people use may only go down.
   app/bench/rules.py [git revision to compare with]"""
import glob, os, re, subprocess, sys
root = os.path.dirname(os.path.abspath(__file__)) + '/../..'; os.chdir(root)
SOME = {'T3 Code': r't3 ?code|\bt3\.|t3tools|t3app', 'Blender': r'blender', 'Obsidian': r'obsidian', 'WhatsApp': r'whatsapp', 'Slack': r'\bslack\b', 'Notion': r'\bnotion\b', 'Figma': r'figma', 'Spotify': r'spotify', 'GitHub': r'github', 'Discord': r'discord', 'Telegram': r'telegram', 'Hugging Face': r'hugging ?face', 'Linear': r'\blinear\.app|\blinear app'}
MANY = {'YouTube': r'youtube', 'Google': r'google', 'Gmail': r'gmail', 'browsers': r'\bchrome\b|safari|firefox'}
OWN = ('T3.swift', 'Blender.swift', 'Agents.swift', 'Work.swift')   # a connection to one program, asleep on a Mac without it
def now(): return {f: open(f, errors='ignore').read() for f in glob.glob('app/Sources/*.swift')}
def then(r): return {f: subprocess.run(['git', 'show', f'{r}:{f}'], capture_output=True, text=True).stdout for f in subprocess.run(['git', 'ls-tree', '-r', '--name-only', r, 'app/Sources'], capture_output=True, text=True).stdout.split()}
def count(t): 
    lines = [l for f, x in t.items() if os.path.basename(f) not in OWN for l in x.split('\n') if not l.strip().startswith('//')]
    return {k: sum(bool(re.search(p, l, re.I)) for l in lines) for k, p in {**SOME, **MANY}.items()}
a = count(now()); b = count(then(sys.argv[1])) if len(sys.argv) > 1 else {}
for t, s in (('only some people use', SOME), ('nearly everybody uses', MANY)):
    print(f"{t}: {sum(a[k] for k in s)}" + (f" (was {sum(b[k] for k in s)})" if b else '')); print('   ' + ', '.join(f'{k} {a[k]}' + (f' (was {b[k]})' if b and b[k] != a[k] else '') for k in s if a[k] or b.get(k)))
if b and sum(a[k] for k in SOME) > sum(b[k] for k in SOME): sys.exit('MORE than before')
