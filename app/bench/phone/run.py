#!/usr/bin/env python3
"""Tests of test_app without a model, on an Android emulator that is already set up and an iPhone simulator. Opens no window and downloads nothing.
   app/bench/phone/run.py app/build-ph                             all of it, on Pixel_8_API_36 and Pixel_2_API_28, and a new iPhone simulator that is deleted again
   app/bench/phone/run.py app/build-ph --on NAME --start NAME2     other emulators: the first is used as it is, the second is started and ended by Ronin
   app/bench/phone/run.py app/build-ph faults                      only the tests with that word in their name
The faults are in app/Main.java and app/Main.swift, each marked FAULT. The last lines say which of them Ronin found."""
import glob, json, os, re, shutil, signal, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
sys.dont_write_bytecode = True; here = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, here); import build
a = sys.argv[1:]; opt = lambda n, d: (a.pop(a.index(n) + 1), a.remove(n))[0] if n in a else d
on, starts = opt('--on', 'Pixel_8_API_36'), opt('--start', 'Pixel_2_API_28'); ronin = os.path.abspath(a[0] + '/Ronin.app/Contents/MacOS/Ronin'); only = a[1:]
base = os.path.expanduser('~/Documents/Ronin Bench'); os.makedirs(base, exist_ok=True); tmp = os.path.realpath(tempfile.mkdtemp(prefix='phone-', dir=base)); adb = build.sdk + '/platform-tools/adb'
apk = tmp + '/it\'s $(touch pwned) "x"; `id`.apk'   # a file name that would do harm if a shell ever read it
def go(*calls, more=(), env={}, wait=300): return subprocess.run([ronin, '--quiet', *more, '--cut', '9000', *[x for n, c in calls for x in ('--tool', n, json.dumps(c))]], capture_output=True, text=True, env={**os.environ, **env}, timeout=wait).stdout
def app(steps=None, name=apk, device=on, **k): return ('test_app', {**({'app': name} if name else {}), **({'device': device} if device else {}), **({'steps': steps} if steps else {}), **k})
def click(n): return {'do': 'click', 'name': n}
def type_(n, t): return {'do': 'type', 'name': n, 'text': t}
def has(o, *w):
    for x in w: assert x in o, f'no "{x}" in:\n{o[-3500:]}'
def hasnt(o, *w):
    for x in w: assert x not in o, f'"{x}" in:\n{o[-3500:]}'
def bad(o): return [l[2:] for l in o.split('\n') if l.startswith('- ')]
def running(avd): return subprocess.run(['pgrep', '-f', f'qemu.*-avd {avd} '], capture_output=True, text=True).stdout.split()
def serial(avd): return next((l.split('\t')[0] for l in subprocess.run([adb, 'devices'], capture_output=True, text=True).stdout.split('\n') if l.startswith('emulator') and avd == subprocess.run([adb, '-s', l.split('\t')[0], 'emu', 'avd', 'name'], capture_output=True, text=True).stdout.split('\n')[0].strip()), None)
def gone(avd, s=20):
    t = time.time()
    while time.time() - t < s:
        if not running(avd): return True
        time.sleep(.3)
    return False
tests, found = [], {}
def test(name, lane):
    def add(f): tests.append((name, lane, f)); return f
    return add

@test('the reader in Phone.swift is the one in Reader.java', 'mac')
def _():
    s = open(here + '/../../Sources/Phone.swift').read(); assert re.search(r'static let reader = "([^"]+)"', s)[1] == build.reader(), 'run build.py reader (or another version of the build tools made it)'

FAKE = r'''#!/bin/sh
# Plays adb with a real phone and two emulators, and writes down what it was asked.
{ for x in "$@"; do printf '%s\036' "$x"; done; printf '\n\035'; } >> "$FAKE_LOG"
case "$*" in devices) printf 'List of devices attached\nR5CTFAKE\tdevice\n'; [ -n "$FAKE_EMU" ] && printf 'emulator-5554\tdevice\nemulator-5556\tdevice\n'; true;; *ro.product.model*) echo "Galaxy Fake";; *"emu avd name"*) echo "Some_Fake";; *) echo no; exit 1;; esac
'''
def fake(call, more=(), emulators=''):
    d = tempfile.mkdtemp(dir=tmp); os.makedirs(d + '/platform-tools'); os.makedirs(d + '/avd'); open(d + '/platform-tools/adb', 'w').write(FAKE); os.chmod(d + '/platform-tools/adb', 0o755); log = d + '/log'; open(log, 'w').close()
    # Ronin hands only a few settings on to adb, so the script gets its own from its text.
    p = d + '/platform-tools/adb'; s = open(p).read().replace('"$FAKE_LOG"', "'" + log.replace("'", "'\\''") + "'").replace('$FAKE_EMU', emulators); open(p, 'w').write(s)
    o = go(call, more=more, env={'ANDROID_HOME': d, 'ANDROID_AVD_HOME': d + '/avd'}); return o, [l.split('\x1e')[:-1] for l in open(log).read().split('\n\x1d') if l]
@test('a real phone that is plugged in is left alone, and only used after a Yes', 'mac')
def _():
    o, log = fake(app(name='com.x.y', device=None)); has(o, 'No Android emulator is set up', 'Galaxy Fake'); hasnt(o, 'asks:'); touched = lambda l: [x for x in l if 'R5CTFAKE' in x and 'getprop ro.product.model' not in x]; assert not touched(log), log
    o, log = fake(app(name='com.x.y', device='Galaxy Fake')); has(o, 'asks: Use your real phone?', 'The user said no'); assert not touched(log), log
    o, log = fake(app(name='com.x.y', device='Galaxy Fake'), more=['--yes']); assert touched(log), log
@test('names can not become commands on the phone', 'mac')
def _():
    evil = "a.b'; touch pwned; echo '$(touch pwned)`touch pwned`\"&& touch pwned\n touch pwned"; o, log = fake(app(name=evil, device=None), emulators='y'); l = [x for x in log if 'shell' in x and 'path' in x[-1] and 'pm' in x[-1]]; assert l, (o, log)
    d = tempfile.mkdtemp(dir=tmp)
    for x in l:
        r = subprocess.run(['/bin/sh', '-c', 'pm() { printf "%s|" "$@"; }\n' + x[-1]], cwd=d, capture_output=True, text=True); assert r.stdout == 'path|' + evil + '|', r
    assert not os.listdir(d), os.listdir(d)
@test('only apps from the own folders, and plain words when something is missing', 'mac')
def _():
    has(go(app(name='/tmp/x.apk')), "user's own folders"); has(go(app(name=tmp + '/none.apk')), "isn't there"); has(go(app(name=tmp + '/x.aab')), "isn't there"); has(go(app(name=None, device=None)), 'Give the app to test'); has(go(app(device='No Such Phone')), 'There is no emulator "No Such Phone"')
    e = tempfile.mkdtemp(dir=tmp); has(go(app(name=e)), 'no built app in that folder')

@test('faults: a whole round through the app', on)
def _():
    o = go(app([type_('Apples', '2'), type_('Pears', '3x'), click('Add up')]), app([click('Use voucher'), click('Say hello'), click('Ask me'), click('Yes, empty it'), {'do': 'select', 'name': 'Country', 'text': 'Peru'}, click('Gift wrap'), type_('Password', 'geheim'), type_('Remarks', 'हिंदी; $(reboot) "\'`id`\\'), click('Send remarks'), {'do': 'scroll', 'direction': 'top'}, {'do': 'home'}, {'do': 'rotate'}, {'do': 'rotate'}, click('Order'), {'do': 'back'}], name=None, device=None), app([{'do': 'wait', 'seconds': 1}], name=None, device=None))
    first, second, third = o.split('test_app -> ')[1:]; p = bad(o); every = '\n'.join(p)
    has(first, 'holds "3", not what was typed'); hasnt(o, 'geheim')
    found['wrong sum'] = 'Total: 6' in first   # 2 and 3: he shows what the app says, and whoever reads it can count
    found['crash'] = 'CRASH: java.lang.IllegalStateException' in every and 'NullPointerException' in every and 'local.ronin.faulty.Main.send(Main.java:' in every and 'Clicked "Order". The app CRASHED' in second
    found['dead button'] = '"Use voucher". NOTHING on the screen changed' in second; found['cut-off text'] = 'Text is cut off: "Orders placed before noon' in every; found['nameless button'] = 'A picture button has no name' in every
    found['keyboard covers a box'] = 'covers the box "Remarks"' in every; found['lost after turning'] = '"2" in "Apples"' in every
    # Nothing may be said about what works.
    has(second, 'It briefly showed: "Hello there"', 'Clicked "Ask me".\n', 'Chose "Peru"', 'Left the app and came back.\n', '1 steps not done'); has(third, 'I opened it again', 'number box "Apples" (empty)')
    odd = [x for x in p if not re.search('CRASH|cut off|has no name|keyboard covers|After turning', x)]; assert not odd, odd
@test('faults: a frozen screen, with the line that hangs', starts)
def _():
    o = go(app([click('Refresh prices'), click('Say hello')], device=starts)); every = '\n'.join(bad(o)); found['freeze'] = 'The app froze' in every and 'It was stuck in local.ronin.faulty.Main' in every; has(o, 'briefly showed: "Hello there"')
@test('text is typed as it is, and private things are asked about', on)
def _():
    evil = 'हिंदी; $(reboot) "\'`id`\\ &|é'; o = go(app([type_('Remarks', evil), click('Send remarks'), {'do': 'scroll', 'direction': 'top'}])); has(o, 'Remarks: ' + evil); hasnt(o, 'not what was typed')
    o = go(('list_folder', {'path': tmp}), app([type_('Remarks', 'my secret')])); has(o, 'asks: Type this into the app?', 'my secret', 'The user said no')
    o = go(('list_folder', {'path': tmp}), app([click('Say hello'), type_('Apples', '-5')]), *[app(name=None, device=None)] * 5); hasnt(o, 'asks:'); has(o, '(Call 6 for this app. Problems the phone showed so far: '); hasnt(o, '(Call 5')
@test('leaves the emulator as it was', on)
def _():
    s = serial(on)
    if not s: return print(f'   (left out: {on} was not running)')
    def state(): return subprocess.run([adb, '-s', s, 'shell', 'ls /data/local/tmp | grep ronin; settings get secure show_ime_with_hard_keyboard; settings get system accelerometer_rotation; settings get system user_rotation; ps -A | grep app_process'], capture_output=True, text=True).stdout.split('\n')
    w = state(); go(app([{'do': 'rotate'}])); time.sleep(1.5); n = state(); assert [x for x in w if 'app_process' not in x] == [x for x in n if 'app_process' not in x], (w, n); assert running(on), 'he ended an emulator that was not his'
@test('starts an emulator himself, and ends it when he quits or is killed', starts)
def _():
    if running(starts) and not gone(starts, 10): return print(f'   (left out: {starts} is running already, and that one is not his to end)')
    t = time.time(); o = go(app(name='Settings', device=starts)); has(o, 'Starting the emulator', 'Opened Settings'); print(f'   from nothing to the first screen: {re.search("test_app: ([0-9.]+) s", o)[1]} s'); assert gone(starts), 'it is still there'
    p = subprocess.Popen([ronin, '--quiet', '--tool', 'test_app', json.dumps({'app': 'Settings', 'device': starts, 'steps': [{'do': 'wait', 'seconds': 20}] * 3})], stdout=subprocess.DEVNULL); t = time.time()
    while not running(starts) and time.time() - t < 20: time.sleep(.2)
    time.sleep(6); assert running(starts); t = time.time()
    while time.time() - t < 40:   # the test app goes too; Android writes that down only after a while
        s = serial(starts); r = s and subprocess.run([adb, '-s', s, 'shell', 'pm uninstall local.ronin.faulty; pm path android; sync'], capture_output=True, text=True).stdout
        if r and 'package:' in r: time.sleep(6); subprocess.run([adb, '-s', s, 'shell', 'sync']); break
        time.sleep(1)
    p.send_signal(signal.SIGKILL); p.wait(); assert gone(starts), 'it outlived him'

@test('iphone: a whole round through the app, on a simulator made for it', starts)   # after the emulator: starting both at once is too much for a Mac
def _():
    if '/Xcode' not in subprocess.run(['xcode-select', '-p'], capture_output=True, text=True).stdout: return print('   (left out: no Xcode)')
    shop = tmp + '/it\'s $(touch pwned) "x"/Shop.app'; build.ios(shop); sim = lambda *x: subprocess.run(['xcrun', 'simctl', *x], capture_output=True, text=True).stdout.strip(); name = f'Ronin bench {os.getpid()}'
    kind = [l for l in sim('list', 'devicetypes').split('\n') if l.startswith('iPhone')]; u = next((x for k in kind[-1:] + kind[::-1] if (x := sim('create', name, re.search(r'\((com\.[^)]+)\)', k)[1]))), ''); assert u, 'no simulator could be made'
    reports = os.path.expanduser('~/Library/Logs/DiagnosticReports')
    try:
        o = go(app([type_('Apples', '2'), type_('Pears', '3'), click('Add up')], name=shop, device=name), app([click('Use voucher'), click('Ask me'), click('Yes, empty it'), {'do': 'press', 'keys': 'enter'}, type_('Remarks', 'é; $(x) "hi"'), {'do': 'press', 'keys': 'enter'}, click('Send remarks'), {'do': 'scroll', 'direction': 'top'}, {'do': 'home'}, {'do': 'rotate'}, {'do': 'rotate'}, click('Order'), {'do': 'back'}], name=None, device=None), ('run_command', {'command': f'for i in $(seq 55); do grep -qs {u} {reports}/Shop-*.ips && break; sleep 2; done', 'seconds': 115}), app([{'do': 'wait', 'seconds': 1}], name=None, device=None), more=['--yes'], wait=500)   # on a very busy Mac the crash report takes over a minute
        first, second, third = o.split('test_app -> ')[1:]; p = bad(o); every = '\n'.join(p); print(f'   from nothing to the first screens and through the app: {", ".join(re.findall("test_app: ([0-9.]+) s", o))} s');
        for k, v in {'wrong sum': 'Total: 6' in first, 'crash': 'CRASH: ' in every and 'Main.swift:' in every and 'Clicked "Order". The app CRASHED' in second, 'dead button': '"Use voucher". NOTHING on the screen changed' in second, 'cut-off text': 'larger letters: "Orders placed before noon' in every, 'nameless button': 'A button has no name' in every, 'keyboard covers a box': 'covers the box "Remarks"' in every}.items(): found['iPhone: ' + k] = v
        has(second, 'Clicked "Use voucher". NOTHING', 'Clicked "Ask me".\n', 'Left the app and came back.\n', 'Turned the phone on its side.\n', '1 steps not done'); has(third, 'I opened it again'); odd = [x for x in p if not re.search('CRASH|cut off|has no name|keyboard covers', x)]; assert not odd, odd
        t = time.time()
        while 'Shutdown' not in next(l for l in sim('list', 'devices').split('\n') if u in l): assert time.time() - t < 30, 'he left the simulator on'; time.sleep(.5)
    finally:
        sim('shutdown', u); sim('delete', u)
        for f in glob.glob(reports + '/Shop-*.ips'):
            if u in open(f, errors='replace').read(): os.remove(f)

def one(name, f):
    t = time.time()
    try: f(); ok = True; print(f'ok    {name} ({time.time() - t:.0f} s)', flush=True)
    except Exception as e: ok = False; print(f'WRONG {name}: {str(e)[-3800:] or type(e).__name__}', flush=True)
    return ok
try:
    build.app(apk); lanes = {}
    for n, lane, f in tests:
        if not only or any(w in n for w in only): lanes.setdefault(lane, []).append((n, f))
    # One emulator does one thing at a time; different ones, and what needs none, go side by side.
    with ThreadPoolExecutor() as x: all_ok = all([*x.map(lambda l: all([one(*t) for t in l]), lanes.values())])
    if found: print('Faults found: ' + ', '.join(k for k, v in found.items() if v) + f'  ({sum(found.values())} of {len(found)})'); missed = [k for k, v in found.items() if not v]; missed and print('NOT found: ' + ', '.join(missed)); all_ok = all_ok and not missed
finally:
    shutil.rmtree(tmp); s = serial(on); s and subprocess.run([adb, '-s', s, 'uninstall', 'local.ronin.faulty'], capture_output=True)   # made for this test, so it goes with it
print('all fine' if all_ok else 'something is wrong'); sys.exit(not all_ok)
