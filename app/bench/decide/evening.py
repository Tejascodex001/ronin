#!/usr/bin/env python3
"""What went wrong in real talks on the evening of 25 December, as checks. No model, nothing on the screen is touched; the recorder films a few seconds into a folder that is thrown away.
   app/bench/decide/evening.py <test build>"""
import json, os, shutil, subprocess, sys, tempfile, time
here = os.path.dirname(os.path.abspath(__file__)); exe = os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin'); bad = n = 0; tmp = tempfile.mkdtemp()
def ronin(*a, s=60, trial=True): return subprocess.run([exe, '--quiet', *a], capture_output=True, text=True, timeout=s, env={**os.environ, **({'RONIN_TRIAL': tmp} if trial else {})}).stdout
def check(what, ok, got=''):
    global n, bad; n += 1; bad += not ok; print(('ok    ' if ok else 'FAIL  ') + what + ('' if ok else f' | {str(got)[-500:]}'))
def ask(t): return ronin('--ask', t)
# The recording: started and stopped by a plain sentence, and it is a real film.
o = ronin('--talk', 'Okay, can you start a screen recording?|3|Okay, stop the video recording.|end'); f = [x for x in os.listdir(tmp) if x.endswith('.mov')]
check('start and stop a recording by a sentence', 'Recording the whole screen' in o and 'Stopped.' in o and len(f) == 1 and os.path.getsize(tmp + '/' + f[0]) > 1000, o)
o = ronin('--talk', 'start recording my screen|1'); f2 = [x for x in os.listdir(tmp) if x.endswith('.mov')]; time.sleep(.5)
check('a recording still going when Ronin ends is saved', len(f2) == 2 and all(os.path.getsize(tmp + '/' + x) > 1000 for x in f2) and tmp not in subprocess.run(['ps', '-axo', 'command'], capture_output=True, text=True).stdout, o)
check('stop with nothing going on says so', 'Nothing is being recorded' in ask('Stop the screen recording'))
for t in ('stop the recording of the meeting notes in my app', 'start the server', 'record a macro in excel', 'finish the video for my client'): check('no recording: ' + t, 'ecording the' not in ask(t) and 'being recorded' not in ask(t))
for t in ('Clear all the chat in this Ronin menu.', 'clear the chat', 'Okay, delete our conversation'): check('clears: ' + t, 'We start fresh' in ask(t))
for t in ('clear the chat with ravi in slack', 'delete the messages from the team channel', 'clear my calendar'): check('does not clear: ' + t, 'We start fresh' not in ask(t))
for s in ('open the website example dot com', 'open example.com', 'Open the site example dot com.'): check('opens at once: ' + s, 'https://example.com' in ask(s))
for s, w in (('okay pause it', 'Paused.'), ('pause that video', 'Paused.'), ('play it again', 'ing.'), ('resume the music', 'ing.')): check('media at once: ' + s, w in ask(s), ask(s))
for s, w in (('Okay, can you go to my browser?', 'Opening'), ('open a new tab and go to wikipedia', 'opened: https://en.wikipedia.org'), ('open the hacker news site', 'opened: https://news.ycombinator.com'), ('go to youtube', 'opened: https://www.youtube.com'), ('go to github.com', 'opened: https://github.com'), ('go back to obsidian', 'Obsidian'), ('Ronan, go to my RDR browser', 'Opening'), ('open my audible browser', 'Opening')): check('at once: ' + s, w in ask(s) and 'brain' not in ask(s), ask(s))
for s in ('go to settings', 'go to the settings on this repo', 'go to collaborators', 'go to sound', 'go to displays'): check('for the brain: ' + s, "don't have a brain" in ask(s), ask(s))
heard = lambda t: ronin('--heard', t).strip().splitlines()[-1]
for t, w in (('Can I change to Deep Seek?', 'TO DeepSeek'), ('Okay, stop, change the model to DeepSeek.', 'TO DeepSeek'), ('Wait, switch to Claude 2', 'Claude 2'), ('stop the server', 'NOTHING'), ('can i use this photo', 'NOTHING')): check('switch: ' + t, w in heard(t), heard(t))
check('his own panel is no app to look at', 'your own panel' in ronin('--tool', 'look_at_screen', json.dumps({'app': 'Ronin'}), trial=False))
check('his name heard wrong', 'Opening' in ask('Ronan, go to my RDR browser') and 'Finding' not in ask('Ronan, go to my RDR browser'), ask('Ronan, go to my RDR browser'))
# The night: twins are found by what is in them, also big ones; work is counted, not dug up; Gmail is not the Mail app.
d = tmp + '/twins'; os.makedirs(d + '/in')
for f, x in (('a.bin', b'A' * 9_000_000), ('in/b.bin', b'A' * 9_000_000), ('c.bin', b'A' * 8_999_999 + b'B'), ('e.txt', b'x'), ('f.txt', b'y'), ('g.txt', b'x'), ('empty', b''), ('empty2', b'')): open(d + '/' + f, 'wb').write(x)
o = ronin('--cut', '3000', '--tool', 'list_folder', json.dumps({'path': d, 'twice': True})); check('twins in a folder', '2 files are there more than once' in o and 'a.bin | in/b.bin' in o and 'e.txt | g.txt' in o and 'c.bin' not in o and 'empty' not in o, o)
o = ronin('--cut', '3000', '--tool', 'agents', '{"action": "week"}', trial=False); check('work of the week', 'last seven days' in o, o)
# "I'm looking" and then the answer: only the answer stays.
p = subprocess.Popen([sys.executable, here + '/../providers/fake.py', tmp + '/b.log', '47931', '47932']); time.sleep(.6)
try:
    say = lambda *s: ronin('--brain', 'http://127.0.0.1:47931/v1', '--model', 'script', '--yes', '--ask', 'please SCRIPT ' + json.dumps(list(s)))
    o = say(['run_command', {'command': 'echo hi'}], 'The answer is hi.'); check('an answer after a tool', 'The answer is hi.' in o, o)
    # What was done at once, without the brain, is told to it with the next question.
    ronin('--brain', 'http://127.0.0.1:47931/v1', '--model', 'script', '--yes', '--talk', 'open calculator|end|please SCRIPT ["ok then"]|end'); l = open(tmp + '/b.log').read()
    check('the brain hears of quick commands', 'done at once, without you' in l and 'open calculator' in l, l[-600:])
    o = ronin('--brain', 'http://127.0.0.1:47931/v1', '--model', 'script', '--yes', '--talk', 'open https://github.com/a/b|end|please SCRIPT ' + json.dumps([['list_folder', {'path': here}], ['open_url', {'url': 'https://github.com/a/b/settings'}], 'there']) + '|end')
    check('the settings of a page he has need no question', 'a/b/settings' in o and 'Open this link?' not in o, o)
    o = ronin('--brain', 'http://127.0.0.1:47931/v1', '--model', 'script', '--yes', '--talk', 'who wrote to me in my gmail SCRIPT ' + json.dumps([['look_at_screen', {'app': 'Mail'}], 'done']) + '|end', trial=False); l = open(tmp + '/b.log').read()
    check('Gmail is not the Mail app', 'The user means Gmail' in l and 'Opening Mail' not in o, o)
    # "Don't open any" holds for the next questions too; "I don't know" rules out nothing.
    def told(*say): open(tmp + '/b.log', 'w').close(); ronin('--brain', 'http://127.0.0.1:47931/v1', '--model', 'script', '--yes', '--talk', '|end|'.join(x + ' SCRIPT ["ok"]' for x in say) + '|end'); return open(tmp + '/b.log').read()
    l = told('dont open any, just look at the list', 'anything urgent in there'); check('a "don\'t" holds for the next question', 'earlier in this talk the user said' in l and 'dont open any' in l.split('earlier in this talk')[-1][:80], l[-500:])
    l = told("I don't know, look at the list", 'no I dont want google', 'anything urgent in there'); check('"I don\'t know" rules out nothing', 'earlier in this talk' not in l, l[-500:])
finally: p.kill(); shutil.rmtree(tmp, ignore_errors=True)
print(f'{n - bad} of {n} good'); sys.exit(bad > 0)
