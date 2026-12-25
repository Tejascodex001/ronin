#!/usr/bin/env python3
"""Which app a said name opens. The same words must always open the same app, and when more than one fits he has to ask.
   app/bench/decide/names.py <test build>"""
import os, plistlib, subprocess, sys
exe = os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin'); bad = n = 0
APPS = ['Claude', 'Claude Duet', 'Google Docs', 'Google Drive', 'Google Sheets', 'Google Chrome', 'Brave Browser', 'Firefox', 'Safari', 'Slack', 'Visual Studio Code', 'T3 Code (Beta)', 'WhatsApp', 'Obsidian', 'Notes', 'System Settings', 'Microsoft Word', 'Microsoft Teams', 'DB Browser for SQLite', 'Warp', 'Mail', 'Maps', 'GitHub Desktop', 'pgAdmin 4', 'Music', 'QuickTime Player', 'Numbers Creator Studio', 'Zed', 'Xcode', 'FindMy', 'VoiceMemos']
WANT = {'claude': 'Claude', 'claude duet': 'Claude Duet', 'google': 'none', 'google docs': 'Google Docs', 'chrome': 'Google Chrome', 'brave': 'Brave Browser', 'fire fox': 'Firefox', 'firefox': 'Firefox', 'whats app': 'WhatsApp', 'WhatsApp.': 'WhatsApp', 'the slack app': 'Slack', 'vs code': 'Visual Studio Code', 'code': 'Visual Studio Code', 't3 code': 'T3 Code (Beta)', 't3': 'T3 Code (Beta)',
  'obsidian': 'Obsidian', 'obsidean': 'Obsidian', 'settings': 'System Settings', 'word': 'Microsoft Word', 'teams': 'Microsoft Teams', 'microsoft': 'ask: Microsoft Word, Microsoft Teams', 'db browser': 'DB Browser for SQLite', 'sqlite': 'DB Browser for SQLite', 'warp': 'Warp', 'git hub desktop': 'GitHub Desktop', 'github': 'none', 'desktop': 'GitHub Desktop',
  'pg admin': 'pgAdmin 4', 'quick time': 'QuickTime Player', 'numbers': 'Numbers Creator Studio', 'find my': 'FindMy', 'voice memos': 'VoiceMemos', 'photoshop': 'none', 'my files': 'none', 'the pdf from yesterday': 'none', 'youtube': 'none', 'ma': 'none', 'a': 'none', '': 'none'}
def names(l, apps=True): 
    o = subprocess.run([exe, '--quiet', *(['--apps', '|'.join(APPS)] if apps else []), '--names', '|'.join(l)], capture_output=True, text=True, timeout=60).stdout
    return [x.split('\t')[1:] for x in o.splitlines() if x.startswith('name\t')]
def check(what, got, want):
    global n, bad; n += 1; bad += got != want
    if got != want: print(f'BAD  {what!r}: {got}, not {want}')
for w, got, _ in names(list(WANT)): check(w, got, WANT[w])
for a in APPS: check(a, names([a])[0][1], a) if a in APPS[:4] else None
for w, got, _ in names(APPS): check('exact ' + w, got, w)
# The browser: the one macOS opens links in, however it is said, three times over.
p = os.path.expanduser('~/Library/Preferences/com.apple.LaunchServices/com.apple.launchservices.secure.plist'); d = plistlib.load(open(p, 'rb')) if os.path.exists(p) else {}
main = next((h.get('LSHandlerRoleAll') for h in d.get('LSHandlers', []) if h.get('LSHandlerURLScheme') == 'https'), 'com.apple.safari').lower()
real = names(['my browser', 'the browser', 'browser', 'my default browser', 'default web browser'] * 3, apps=False); one = {r[1] for r in real}; check('always the same browser', len(one), 1)
u = f'/Applications/{one.pop()}.app/Contents/Info.plist'; check('and it is the default one', plistlib.load(open(u, 'rb'))['CFBundleIdentifier'].lower(), main)
ms = sorted(float(r[2]) for r in real[1:]); print(f'{n - bad} of {n} right. On the real list of apps: usually {ms[len(ms) // 2]} ms.')
sys.exit(bad > 0)
