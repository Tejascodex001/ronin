"""python bench/lowend.py target/release/ronin.exe [llama-server model.gguf]
Run on a clean Windows runner. Uses the same download as local.py. No tools execute.
The first request includes the full prompt. Later requests restore the system slot.
"""
import ctypes, json, os, socket, statistics, subprocess, sys, tempfile, threading, time
from pathlib import Path
from urllib.request import build_opener, ProxyHandler, Request

CASES = [
    ('write_file', 'Write milk and eggs to Documents/shopping.txt'),
    ('open_app', 'Open Notepad'),
    ('quit_app', 'Close Calculator'),
    ('set_timer', 'Set a timer for five minutes'),
    ('set_volume', 'Set the sound volume to 35 percent'),
    ('list_folder', 'List the files in my Downloads folder'),
    ('find_files', 'Find all files named budget.xlsx'),
    ('read_file', 'Read Documents/plan.txt'),
    ('open_url', 'Open https://example.org in my browser'),
    ('web_search', 'Search the web yourself for the weather in Mumbai today'),
    ('look_at_screen', 'Read what is on my screen right now'),
    ('media', 'Pause the music'),
]
PROFILES = [
    ('packed', '-t 2 -tb 2 -ub 256'),
    ('lean', '-t 2 -tb 2 -ub 256 --no-repack'),
    ('prompt4', '-t 2 -tb 4 -ub 256'),
    ('smallbatch', '-t 2 -tb 2 --no-repack -b 512 -ub 128'),
    ('q8', '-t 2 -tb 2 -ub 256 --no-repack -fa on -ctk q8_0 -ctv q8_0'),
]
clock = time.monotonic
deadline = clock() + 570
http = build_opener(ProxyHandler({}))

def remaining():
    if clock() >= deadline:
        raise TimeoutError('benchmark budget exhausted')
    return deadline - clock()

def memory(proc):
    if os.name != 'nt':
        rss = subprocess.check_output(['ps', '-o', 'rss=', '-p', str(proc.pid)])
        return 0, int(rss) * 1024
    # PROCESS_MEMORY_COUNTERS_EX starts with two DWORDs, followed by nine SIZE_Ts.
    class Counters(ctypes.Structure):
        _fields_ = [('cb', ctypes.c_uint32), ('faults', ctypes.c_uint32), ('sizes', ctypes.c_size_t * 9)]
    m = Counters()
    m.cb = ctypes.sizeof(m)
    if not ctypes.windll.psapi.GetProcessMemoryInfo(ctypes.c_void_p(int(proc._handle)), ctypes.byref(m), m.cb):
        raise ctypes.WinError()
    return m.sizes[8], m.sizes[1]

def run(name, flags, server, model, prompt, folder):
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    root = f'http://127.0.0.1:{port}'
    def request(path, **body):
        req = Request(root + path, json.dumps(body).encode(), {'Content-Type': 'application/json'})
        return http.open(req, timeout=remaining())
    def post(path, **body):
        with request(path, **body) as r:
            return json.load(r)
    def messages(text):
        return [dict(role='system', content=prompt['system']), dict(role='user', content=text)]
    args = [server, '-m', model, '-a', 'ronin-2b', '--port', str(port), '--host', '127.0.0.1',
            '--slot-save-path', folder, *'-ngl 0 --device none -c 8192 -np 1 -ctxcp 4 -cram 0 --no-ui --reasoning off --offline'.split(),
            *flags.split()]
    print(name, flags, flush=True)
    start = clock()
    with tempfile.TemporaryFile() as log:
        remaining()
        proc = subprocess.Popen(args, stdout=log, stderr=log,
                                creationflags=getattr(subprocess, 'BELOW_NORMAL_PRIORITY_CLASS', 0))
        timer = threading.Timer(max(0, deadline - clock()), proc.kill)
        timer.start()
        try:
            while True:
                if proc.poll() is not None or clock() - start > 60:
                    raise RuntimeError('server failed to start')
                try:
                    with http.open(root + '/health', timeout=min(2, remaining())):
                        break
                except OSError:
                    time.sleep(.1)
            ready = clock() - start
            first, wrong, samples = [], [], []
            tokens = millis = 0
            for i, (expected, question) in enumerate(CASES):
                t = clock()
                if i:
                    if not post('/slots/0?action=restore', filename='prefix.bin')['n_restored']:
                        raise RuntimeError('empty slot')
                tool = ''
                timing = None
                with request('/v1/chat/completions', model='ronin-2b', messages=messages('(Monday 28 December 2026, 3:05 PM) ' + question),
                             tools=prompt['tools'], stream=True, temperature=0, max_tokens=64, cache_prompt=True) as r:
                    for line in r:
                        if not line.startswith(b'data: ') or line.strip() == b'data: [DONE]':
                            continue
                        event = json.loads(line[6:])
                        timing = event.get('timings') or timing
                        delta = (event.get('choices') or [{}])[0].get('delta', {})
                        calls = delta.get('tool_calls') or []
                        if len(first) == i and (calls or (delta.get('content') or '').strip()):
                            first.append(clock() - t)
                        for call in calls:
                            if call.get('index', 0) == 0:
                                tool += call.get('function', {}).get('name') or ''
                if len(first) == i:
                    first.append(float('inf'))
                if tool != expected:
                    wrong.append(expected + '->' + (tool or 'none'))
                tokens += timing['predicted_n']
                millis += timing['predicted_ms']
                samples.append(memory(proc))
                if not i:
                    speed = timing['prompt_per_second']
                    p = post('/apply-template', messages=messages('QQRONINQQ'), tools=prompt['tools'])['prompt']
                    post('/completion', prompt=p[:p.rindex('QQRONINQQ')], n_predict=0, cache_prompt=True)
                    if not post('/slots/0?action=save', filename='prefix.bin')['n_saved']:
                        raise RuntimeError('empty prefix')
            private, working = (max(col) / 2**20 for col in zip(*samples))
            own = f'{private:.0f}' if os.name == 'nt' else 'n/a'
            print(f'{name}: ready {ready:.2f}s first word/tool cold {first[0]:.2f}s restored median {statistics.median(first[1:]):.2f}s '
                  f'prompt {speed:.1f} answer {1000*tokens/millis:.1f} tok/s '
                  f'max post-answer private {own} working {working:.0f} MiB correct {len(CASES)-len(wrong)}/{len(CASES)}', *wrong, flush=True)
        except Exception:
            log.seek(0)
            print(log.read()[-1400:].decode(errors='replace'))
            raise
        finally:
            timer.cancel()
            proc.kill()
            proc.wait(timeout=5)

def main(exe, *paths):
    env = dict(os.environ, RONIN_BRAIN='ronin-2b')
    if paths:
        server, model = paths
    else:
        home = Path(env['RONIN_TRIAL']) if env.get('RONIN_TRIAL') else Path(env['LOCALAPPDATA']) / 'Ronin'
        server, model = home/'brain/engine-b13747/llama-server.exe', home/'brain/ronin-2b.gguf'
        out = subprocess.check_output([exe, '--get-brain'], env=env, timeout=remaining())
        if b'Ok(())' not in out:
            raise RuntimeError(out[-500:])
    print('logical CPUs', os.cpu_count(), server, model)
    with tempfile.TemporaryDirectory() as folder:
        env['RONIN_TRIAL'] = folder
        prompt = json.loads(subprocess.check_output([exe, '--local-prompt'], env=env, timeout=remaining()))
        for name, flags in PROFILES:
            run(name, flags, server, model, prompt, folder)
            (Path(folder) / 'prefix.bin').unlink()

if __name__ == '__main__':
    main(*sys.argv[1:])
