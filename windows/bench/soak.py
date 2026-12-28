#!/usr/bin/env python3
"""Soak test for Ronin: sends ~150 mixed requests to one long-lived process.

Usage:
    python bench/soak.py target/release/ronin.exe [--count 150] [--warmup 30] [--deadline 90]

Standard library only. Uses temp folders only and exits 1 if any limit is broken.
"""
import argparse
import ctypes
import json
import os
import pathlib
import queue
import re
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

for _stream in (sys.stdout, sys.stderr):
    if hasattr(_stream, 'reconfigure'):
        _stream.reconfigure(encoding='utf-8', errors='replace')

END_MARK = '---END---'
MAX_MEM_GROWTH_MB = 8.0
MAX_HANDLE_GROWTH = 20
MAX_GUI_GROWTH = 10
MAX_SLOWDOWN = 1.5


def fwd(p):
    return str(p).replace('\\', '/')


def sse_bytes(payload):
    if isinstance(payload, str):
        delta = {'content': payload}
        finish = 'stop'
    else:
        name, args, call_id = payload
        delta = {
            'tool_calls': [{
                'index': 0,
                'id': call_id,
                'type': 'function',
                'function': {'name': name, 'arguments': json.dumps(args)},
            }]
        }
        finish = 'tool_calls'
    chunks = [
        {'index': 0, 'delta': delta, 'finish_reason': None},
        {'index': 0, 'delta': {}, 'finish_reason': finish},
    ]
    return (
        b''.join(b'data: ' + json.dumps({'choices': [c]}).encode('utf-8') + b'\n\n' for c in chunks)
        + b'data: [DONE]\n\n'
    )


def build_sampler():
    """Return sample(pid) -> dict with mem_mb, handles, gdi, user (None where unsupported)."""
    if os.name == 'nt':
        from ctypes import wintypes

        class PROCESS_MEMORY_COUNTERS_EX(ctypes.Structure):
            _fields_ = [
                ('cb', wintypes.DWORD),
                ('PageFaultCount', wintypes.DWORD),
                ('PeakWorkingSetSize', ctypes.c_size_t),
                ('WorkingSetSize', ctypes.c_size_t),
                ('QuotaPeakPagedPoolUsage', ctypes.c_size_t),
                ('QuotaPagedPoolUsage', ctypes.c_size_t),
                ('QuotaPeakNonPagedPoolUsage', ctypes.c_size_t),
                ('QuotaNonPagedPoolUsage', ctypes.c_size_t),
                ('PagefileUsage', ctypes.c_size_t),
                ('PeakPagefileUsage', ctypes.c_size_t),
                ('PrivateUsage', ctypes.c_size_t),
            ]

        kernel32 = ctypes.WinDLL('kernel32', use_last_error=True)
        user32 = ctypes.WinDLL('user32', use_last_error=True)

        open_process = kernel32.OpenProcess
        open_process.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
        open_process.restype = wintypes.HANDLE

        close_handle = kernel32.CloseHandle
        close_handle.argtypes = [wintypes.HANDLE]
        close_handle.restype = wintypes.BOOL

        get_mem = getattr(kernel32, 'K32GetProcessMemoryInfo', None)
        if get_mem is None:
            psapi = ctypes.WinDLL('psapi', use_last_error=True)
            get_mem = psapi.GetProcessMemoryInfo
        get_mem.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD]
        get_mem.restype = wintypes.BOOL

        get_handles = kernel32.GetProcessHandleCount
        get_handles.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD)]
        get_handles.restype = wintypes.BOOL

        get_gui = user32.GetGuiResources
        get_gui.argtypes = [wintypes.HANDLE, wintypes.DWORD]
        get_gui.restype = wintypes.DWORD

        PROCESS_QUERY_INFORMATION = 0x0400
        PROCESS_VM_READ = 0x0010
        PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
        GR_GDIOBJECTS = 0
        GR_USEROBJECTS = 1

        def sample(pid):
            handle = open_process(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, False, pid)
            if not handle:
                handle = open_process(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
            if not handle:
                err = ctypes.get_last_error()
                raise OSError(f'OpenProcess({pid}) failed with error {err}')
            try:
                pmc = PROCESS_MEMORY_COUNTERS_EX()
                pmc.cb = ctypes.sizeof(pmc)
                if not get_mem(handle, ctypes.byref(pmc), pmc.cb):
                    raise OSError(f'GetProcessMemoryInfo failed with error {ctypes.get_last_error()}')
                hcount = wintypes.DWORD()
                if not get_handles(handle, ctypes.byref(hcount)):
                    raise OSError(f'GetProcessHandleCount failed with error {ctypes.get_last_error()}')
                gdi = int(get_gui(handle, GR_GDIOBJECTS))
                user = int(get_gui(handle, GR_USEROBJECTS))
                return {
                    'mem_mb': pmc.PrivateUsage / (1024 * 1024),
                    'handles': int(hcount.value),
                    'gdi': gdi,
                    'user': user,
                }
            finally:
                close_handle(handle)

        return 'private bytes', sample

    def sample(pid):
        r = subprocess.run(['ps', '-o', 'rss=', '-p', str(pid)], capture_output=True, text=True, timeout=5)
        raw = r.stdout.strip()
        if r.returncode != 0 or not raw:
            raise OSError(f'ps failed for pid {pid}: {r.stderr.strip()}')
        rss_kb = int(raw.splitlines()[0].strip())
        return {
            'mem_mb': rss_kb / 1024.0,
            'handles': None,
            'gdi': None,
            'user': None,
        }

    return 'RSS (macOS)', sample


def make_requests(work, sample_file, keep_file, count):
    W = fwd(work)
    S = fwd(sample_file)
    K = fwd(keep_file)
    kinds = ['talk', 'read', 'write', 'list', 'screen', 'refused', 'cut', 'cmd']
    reqs = []
    for i in range(count):
        kind = kinds[i % len(kinds)]
        tag = f'SOAK-{i:03d}-{kind}'
        if kind == 'talk':
            prompt = f'[{tag}] Say hello briefly.'
            steps = ['Hello!']
        elif kind == 'read':
            prompt = f'[{tag}] Read {S}.'
            steps = [('read_file', {'path': S}), 'Read it.']
        elif kind == 'write':
            target = f'{W}/note-{i:03d}.txt'
            prompt = f'[{tag}] Write a note to {target}.'
            steps = [('write_file', {'path': target, 'text': f'soak note {i}\n' * 16}), 'Saved.']
        elif kind == 'list':
            prompt = f'[{tag}] List {W}.'
            steps = [('list_folder', {'path': W}), 'Listed.']
        elif kind == 'screen':
            prompt = f'[{tag}] Look at the screen.'
            steps = [('look_at_screen', {}), 'Seen.']
        elif kind == 'refused':
            prompt = f'[{tag}] What is in {K}?'
            steps = [('trash_file', {'path': K}), 'Left alone.']
        elif kind == 'cut':
            prompt = f'[{tag}] Tell me a story.'
            steps = ['__CUT__']
        else:
            cmd = 'ls' if os.name != 'nt' else f'Get-ChildItem "{W}" -Filter keep.txt'
            prompt = f'[{tag}] Check folder {W}.'
            steps = [('run_command', {'command': cmd, 'folder': W}), 'Checked.']
        reqs.append((kind, tag, prompt, steps))
    return reqs


class SoakBrain:
    def __init__(self, scripts):
        self.scripts = scripts
        self.lock = threading.Lock()
        self.server = self._build()
        self.base = f'http://127.0.0.1:{self.server.server_port}'
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def _build(self):
        parent = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = 'HTTP/1.0'

            def log_message(self, *args):
                pass

            def send_bytes(self, code, data, ctype='application/json'):
                self.send_response(code)
                self.send_header('Content-Type', ctype)
                self.send_header('Content-Length', str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def do_GET(self):
                if self.path.startswith('/v1/models'):
                    return self.send_bytes(200, json.dumps({'data': [{'id': 'soak'}]}).encode('utf-8'))
                return self.send_bytes(404, b'{}')

            def do_POST(self):
                length = int(self.headers.get('Content-Length') or 0)
                raw = self.rfile.read(length) if length else b'{}'
                if not self.path.startswith('/v1/chat/completions'):
                    return self.send_bytes(404, b'{}')
                body = json.loads(raw.decode('utf-8', 'replace'))
                ms = body.get('messages', [])
                u = max(i for i, m in enumerate(ms) if m.get('role') == 'user' and not str(m.get('content', '')).startswith('(The app'))
                user_text = str(ms[u].get('content', ''))
                m = re.search(r'\[(SOAK-\d{3,}-[a-z]+)\]', user_text)
                if not m or m.group(1) not in parent.scripts:
                    return self.send_bytes(200, sse_bytes(f'SCRIPT BROKE: unknown tag in {user_text[:120]!r}'), 'text/event-stream')
                tag = m.group(1)
                step_idx = sum(1 for msg in ms[u + 1:] if msg.get('role') == 'tool')
                steps = parent.scripts[tag]
                action = steps[min(step_idx, len(steps) - 1)]
                if action == '__CUT__':
                    self.send_response(200)
                    self.send_header('Content-Type', 'text/event-stream')
                    self.send_header('Content-Length', '4096')
                    self.end_headers()
                    partial = (
                        b'data: '
                        + json.dumps({'choices': [{'index': 0, 'delta': {'content': 'Half'}, 'finish_reason': None}]}).encode('utf-8')
                        + b'\n\n'
                    )
                    try:
                        self.wfile.write(partial)
                        self.wfile.flush()
                    except OSError:
                        pass
                    self.close_connection = True
                    try:
                        self.connection.shutdown(socket.SHUT_RDWR)
                    except OSError:
                        pass
                    try:
                        self.connection.close()
                    except OSError:
                        pass
                    return
                if isinstance(action, tuple):
                    return self.send_bytes(200, sse_bytes((action[0], action[1], f'call_{tag}_{step_idx}')), 'text/event-stream')
                return self.send_bytes(200, sse_bytes(action), 'text/event-stream')

        return ThreadingHTTPServer(('127.0.0.1', 0), Handler)

    def close(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=3)


def fmt_opt(v, suffix=''):
    return 'n/a' if v is None else f'{v}{suffix}'


def fmt_delta(a, b, is_float=False):
    if a is None or b is None:
        return 'n/a'
    d = b - a
    return f'{d:+.2f}' if is_float else f'{d:+d}'


def start_reader(stream):
    q = queue.Queue()

    def pump():
        try:
            for line in iter(stream.readline, b''):
                q.put(line)
        finally:
            q.put(None)

    threading.Thread(target=pump, daemon=True).start()
    return q


def read_until_end(q, proc, deadline):
    lines = []
    while True:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError('soak deadline exceeded while waiting for response')
        try:
            line = q.get(timeout=remaining)
        except queue.Empty:
            raise TimeoutError('soak deadline exceeded while waiting for response')
        if line is None:
            rc = proc.poll()
            raise RuntimeError(f'ronin exited early (code={rc})')
        text = line.decode('utf-8', 'replace').rstrip('\r\n')
        if text == END_MARK:
            return '\n'.join(lines)
        lines.append(text)


def main():
    parser = argparse.ArgumentParser(description='Long-run soak test for Ronin in one process.')
    parser.add_argument('exe', help='Path to ronin binary')
    parser.add_argument('--count', type=int, default=150, help='Total requests (default: 150)')
    parser.add_argument('--warmup', type=int, default=30, help='Warm-up requests before measuring growth (default: 30)')
    parser.add_argument('--deadline', type=float, default=90.0, help='Max wall time in seconds (default: 90)')
    args = parser.parse_args()

    if args.count < args.warmup + 60:
        parser.error('--count must be at least --warmup + 60')

    exe = os.path.abspath(args.exe)
    tmp = pathlib.Path(tempfile.mkdtemp(prefix='ronin-soak-'))
    work = tmp / 'work'
    work.mkdir(parents=True, exist_ok=True)
    sample_file = work / 'sample.txt'
    sample_file.write_text('soak sample line\n' * 120, encoding='utf-8')
    keep_file = work / 'keep.txt'
    keep_file.write_text('do not delete this file\n', encoding='utf-8')

    reqs = make_requests(work, sample_file, keep_file, args.count)
    scripts = {tag: steps for _, tag, _, steps in reqs}
    brain = SoakBrain(scripts)
    mem_label, sample = build_sampler()

    minds_path = tmp / 'minds.json'
    keys_path = tmp / 'keys.json'
    minds_path.write_text(
        json.dumps([{'id': 'a', 'name': 'Script', 'url': brain.base + '/v1', 'model': 'soak', 'kind': 'openai'}]),
        encoding='utf-8',
    )
    keys_path.write_text('{}', encoding='utf-8')

    env = {
        **os.environ,
        'RONIN_FULL': '1',
        'RONIN_HASTE': '0.01',
        'HOME': str(tmp),
        'USERPROFILE': str(tmp),
    }

    proc = None
    t_start = time.monotonic()
    deadline = t_start + args.deadline
    samples = {}
    times = []
    errors = []

    try:
        proc = subprocess.Popen(
            [exe, '--ask-many', '--minds', str(minds_path), '--keys', str(keys_path)],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            env=env,
        )
        out_q = start_reader(proc.stdout)
        samples[0] = sample(proc.pid)

        for idx, (kind, tag, prompt, _) in enumerate(reqs, start=1):
            # On Windows monotonic() may only move every 16 ms, longer than most requests take.
            t0 = time.perf_counter()
            proc.stdin.write((prompt + '\n').encode('utf-8'))
            proc.stdin.flush()
            out = read_until_end(out_q, proc, deadline)
            dt = time.perf_counter() - t0
            times.append(dt)

            if 'SCRIPT BROKE' in out:
                errors.append(f'#{idx} ({kind}): script broke: {out[-200:]}')
            if kind == 'refused' and (not keep_file.exists() or 'refused' not in out):
                errors.append(f'#{idx} (refused): expected refusal and kept file')
            if kind == 'cut' and 'lost' not in out.lower() and 'cut off' not in out.lower():
                errors.append(f'#{idx} (cut): unexpected reply: {out[-200:]}')
            # A step that failed quietly would make the numbers worthless.
            proof = {'read': 'soak sample line', 'list': 'note-', 'cmd': 'keep.txt', 'screen': 'look_at_screen'}.get(kind)
            if proof and proof not in out:
                errors.append(f'#{idx} ({kind}): no sign of {proof!r}: {out[-300:]}')
            if kind == 'write':
                note = work / f'note-{idx - 1:03d}.txt'
                if not note.exists():
                    errors.append(f'#{idx} (write): file was not created: {note}')

            if idx == args.warmup or idx == args.count or idx % 30 == 0:
                samples[idx] = sample(proc.pid)

        proc.stdin.close()
        proc.wait(timeout=5)
    except Exception as exc:
        errors.append(f'run failed: {exc}')
        if proc and proc.poll() is None:
            proc.kill()
            proc.wait(timeout=5)
    finally:
        brain.close()
        shutil.rmtree(tmp, ignore_errors=True)

    total_s = time.monotonic() - t_start
    if total_s > args.deadline:
        errors.append(f'exceeded deadline: {total_s:.1f}s > {args.deadline:.1f}s')

    if args.warmup not in samples or args.count not in samples:
        print(f'SOAK FAILED ({total_s:.1f}s):', *errors, sep='\n  ')
        sys.exit(1)

    base = samples[args.warmup]
    end = samples[args.count]
    peak_mem = max(s['mem_mb'] for k, s in samples.items() if k >= args.warmup)
    early_med = statistics.median(times[args.warmup:args.warmup + 30])
    late_med = statistics.median(times[-30:])
    ratio = late_med / early_med if early_med > 0 else float('inf')

    mem_delta = end['mem_mb'] - base['mem_mb']
    h_delta = None if base['handles'] is None else end['handles'] - base['handles']
    gdi_delta = None if base['gdi'] is None else end['gdi'] - base['gdi']
    user_delta = None if base['user'] is None else end['user'] - base['user']

    checks = [
        (mem_label, f'{base["mem_mb"]:.2f} MB', f'{end["mem_mb"]:.2f} MB', f'{mem_delta:+.2f} MB', f'<= +{MAX_MEM_GROWTH_MB:.0f} MB', mem_delta <= MAX_MEM_GROWTH_MB),
        ('handles', fmt_opt(base['handles']), fmt_opt(end['handles']), fmt_delta(base['handles'], end['handles']), f'<= +{MAX_HANDLE_GROWTH}', h_delta is None or h_delta <= MAX_HANDLE_GROWTH),
        ('GDI objects', fmt_opt(base['gdi']), fmt_opt(end['gdi']), fmt_delta(base['gdi'], end['gdi']), f'<= +{MAX_GUI_GROWTH}', gdi_delta is None or gdi_delta <= MAX_GUI_GROWTH),
        ('USER objects', fmt_opt(base['user']), fmt_opt(end['user']), fmt_delta(base['user'], end['user']), f'<= +{MAX_GUI_GROWTH}', user_delta is None or user_delta <= MAX_GUI_GROWTH),
        ('median time', f'{early_med * 1000:.1f} ms', f'{late_med * 1000:.1f} ms', f'{ratio:.2f}x', f'<= {MAX_SLOWDOWN:.2f}x', ratio <= MAX_SLOWDOWN),
    ]

    print(f'Soak: {args.count} requests (warmup {args.warmup}) in {total_s:.2f}s | peak after warmup: {peak_mem:.2f} MB')
    print(f'{"Metric":<16} {"Base (31-60/#30)":>17} {"End (last 30/#N)":>17} {"Change":>11} {"Limit":>12} {"Status":>6}')
    print('-' * 84)
    failed = False
    for name, b_s, e_s, d_s, lim_s, ok in checks:
        status = 'ok' if ok else 'FAIL'
        if not ok:
            failed = True
        print(f'{name:<16} {b_s:>17} {e_s:>17} {d_s:>11} {lim_s:>12} {status:>6}')

    if errors:
        failed = True
        print('\nErrors:')
        for e in errors[:10]:
            print(f'  {e}')

    sys.exit(1 if failed else 0)


if __name__ == '__main__':
    main()
