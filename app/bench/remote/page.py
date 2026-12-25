#!/usr/bin/env python3
"""Starts a Ronin just for the checks in browser-tests, with a pretend brain.   app/bench/remote/page.py app/build-x"""
import os, shutil, subprocess, sys, tempfile, time

here = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, here + '/../../../browser-tests')
from helpers import AT, DIR, PIPE, SAID  # noqa: E402

app = os.path.join(os.path.abspath(sys.argv[1]), 'Ronin.app/Contents/MacOS/Ronin')
shutil.rmtree(DIR, ignore_errors=True)
os.makedirs(DIR, mode=0o700)
os.mkfifo(PIPE, 0o600)
brain = subprocess.Popen([sys.executable, here + '/../providers/fake.py', DIR + '/brain.log', '47911', '47912'])
open(DIR + '/brain.log', 'a').close()
time.sleep(.5)
hold = os.open(PIPE, os.O_RDWR)  # keeps the pipe open between two checks
work = tempfile.mkdtemp()
with open(SAID, 'w') as said:
    ronin = subprocess.Popen(
        [app, '--quiet', '--remote', str(AT), '--remote-folder', work, '--brain', 'http://127.0.0.1:47911/v1', '--model', 'script', '--asks', 'always',
         '--apps', 'Madeup Player|Madeup Studio'],
        env={**os.environ, 'RONIN_TRIAL': work}, stdin=hold, stdout=said, stderr=subprocess.STDOUT)
print(f'http://127.0.0.1:{AT}', flush=True)
try:
    ronin.wait()
except KeyboardInterrupt:
    pass
finally:
    ronin.kill()
    brain.kill()
