"""The brain that runs on the PC itself, measured on this machine: getting it, first start, later starts, each step, memory.
python bench/local.py ronin.exe"""
import os, re, subprocess, sys, time, pathlib
sys.stdout.reconfigure(errors='replace', line_buffering=True)
exe = os.path.abspath(sys.argv[1])
read = pathlib.Path(os.environ['LOCALAPPDATA']) / 'Ronin' / 'brain' / 'read'
ASKS = ['Write a note called shopping with milk and eggs', 'What did I ask you to buy?']
bad = good = 0

def run(what, args, extra='', wait=400):
    e = dict(os.environ, RONIN_BRAIN='ronin-2b', RONIN_BRAIN_ARGS=extra)
    t = time.time()
    try:
        r = subprocess.run([exe] + args, env=e, capture_output=True, timeout=wait)
        out = (r.stdout + r.stderr).decode('utf-8', 'replace')
    except subprocess.TimeoutExpired as x:
        out = (x.stdout or b'').decode('utf-8', 'replace') + '\nTOO SLOW'
    print(f'== {what}: {time.time() - t:.1f} s')
    print('\n'.join('   ' + l[:260] for l in out.splitlines() if '%' not in l or 'step' not in l))
    return out

def ask(what, extra):
    global good
    began = time.time()
    o = run(what, ['--local'] + [x for a in ASKS for x in ('--ask', a)], extra)
    # What is on the disk counts, not what he says.
    home = pathlib.Path.home()
    new = [f for d in (home, home / 'Documents', home / 'Desktop') for f in (d.glob('*') if d == home else d.rglob('*'))
           if f.is_file() and f.stat().st_mtime >= began - 1 and f.suffix in ('.md', '.txt')]
    ok = any(re.search('milk|egg', f.read_text('utf-8', 'replace') + f.name, re.I) for f in new)
    print('     on the disk:', ', '.join(f.name for f in new) or 'NOTHING')
    ok &= bool(re.search(r'RONIN \(This PC\).*(milk|egg)', o.split('YOU: ' + ASKS[1])[-1], re.I | re.S))
    print(f'   {"ok   " if ok else "WRONG"} {what}')
    good += ok

print('cores', os.cpu_count())
o = run('get it', ['--get-brain'], wait=900)
bad += 'Ok(())' not in o
# The quick model, with the sentences whose meaning is known.
o = run('quick model', ['--quick-model'], wait=900)
bad += not re.search(r'quick model: (8\d|9\d) of 94 right, 0 done wrong', o)
ask('first request after getting it, 2 threads', '-t 2 -tb 2')
# Two threads: about what an old laptop has. The machine's processor is still a server's.
for f in read.glob('*') if read.is_dir() else []:
    f.unlink()
ask('first time ever, 2 threads', '-t 2 -tb 2')
ask('later start, 2 threads', '-t 2 -tb 2')
ask('later start, 2 threads, not repacked', '-t 2 -tb 2 --no-repack')
ask('later start, all threads', '')
left = subprocess.run(['tasklist', '/fi', 'imagename eq llama-server.exe'], capture_output=True, text=True).stdout
print('ok  nothing left running' if 'llama-server' not in left else 'BAD the server still runs')
bad += 'llama-server' in left
# A brain this small takes a wrong turn now and then. A program that is broken gets none or one right.
print(f'jobs done right: {good} of 5')
bad += good < 3
sys.exit(bad > 0)
