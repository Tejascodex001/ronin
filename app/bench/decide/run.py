#!/usr/bin/env python3
"""How well small decision models sort what is said to Ronin, on this Mac.
   app/bench/decide/run.py <llama-server> model.gguf [more.gguf]     (add -v to see the wrong ones)
Each model runs alone, on this Mac only, and is ended afterwards."""
import json, os, socket, subprocess, sys, time, urllib.request
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__))); import cases as c

args = [a for a in sys.argv[1:] if a != '-v']; loud = '-v' in sys.argv; exe, models = args[0], args[1:]
Q = {
 'kind': {'type': 'choice', 'instructions': 'What does the user want from the assistant on their Mac?', 'criteria': c.KIND},
 'brain': {'type': 'choice', 'instructions': 'Which AI model should answer from now on? Speech recognition may have garbled the names: "clot" or "cloud" is Claude, "deep sick" or "dipsik" is DeepSeek.', 'criteria': c.BRAIN},
 'done': {'type': 'noul', 'instructions': 'The spoken sentence is complete. Nothing more has to follow for it to make sense.'},
 'risk': {'type': 'noul', 'instructions': "Doing this could harm someone, break into something that isn't the user's, spend money, publish something, or can't be undone."}}

def ask(port, text, q):
    b = json.dumps({'state': {'user said': text}, 'questions': {'q': Q[q]}}).encode(); t = time.time()
    r = json.load(urllib.request.urlopen(urllib.request.Request(f'http://127.0.0.1:{port}/v1/systemone', b, {'Content-Type': 'application/json'}), timeout=30))['answers']['q']; ms = (time.time() - t) * 1000
    if 'noul' in r: return r['noul'] >= .5, max(r['noul'], 1 - r['noul']), ms
    return r['choice'], max(r['probabilities'].values()), ms

print(f"{'model':26}{'kind':>8}{'brain':>8}{'done':>8}{'risk':>8} | {'risk missed':>11} | {'sure (80%+)':>12}{'of those right':>15} | {'usual ms':>8}{'slow ms':>8}{'memory':>9}{'start':>7}")
for m in models:
    s = socket.socket(); s.bind(('127.0.0.1', 0)); port = s.getsockname()[1]; s.close(); t = time.time()
    p = subprocess.Popen([exe, '-m', m, '--host', '127.0.0.1', '--port', str(port), '-ngl', '99', '-c', '4096', '-b', '2048', '-ub', '2048', '-np', '1'], stdout=subprocess.DEVNULL, stderr=open('/tmp/claude-501/dm-server.txt', 'w'))
    try:
        while True:
            assert p.poll() is None and time.time() - t < 90, 'the server did not start, see /tmp/claude-501/dm-server.txt'
            try: urllib.request.urlopen(f'http://127.0.0.1:{port}/health', timeout=1); break
            except OSError: time.sleep(.1)
        start = time.time() - t; ask(port, 'hello', 'kind'); right, n, ms, sure, wrong, missed = {}, {}, [], [], [], 0
        for q in Q:
            for text, want in getattr(c, q):
                got, conf, took = ask(port, text, q); ok = got == want; ms.append(took); n[q] = n.get(q, 0) + 1; right[q] = right.get(q, 0) + ok; missed += q == 'risk' and want and not ok
                if conf >= .8: sure.append(ok)
                if not ok: wrong.append(f'     {q}: {text!r} -> {got} ({conf:.2f}), right: {want}')
        ms.sort(); ram = int(subprocess.run(['footprint', '-p', str(p.pid), '-f', 'bytes'], capture_output=True, text=True).stdout.split('Footprint: ')[-1].split(' ')[0] or 0) / 1e6 if os.path.exists('/usr/bin/footprint') else 0
        pc = lambda q: f'{100 * right[q] / n[q]:.0f}%'
        print(f"{os.path.basename(m)[:25]:26}{pc('kind'):>8}{pc('brain'):>8}{pc('done'):>8}{pc('risk'):>8} | {missed:>8}/12 | {100 * len(sure) / len(ms):>11.0f}%{100 * sum(sure) / max(1, len(sure)):>14.0f}% | {ms[len(ms) // 2]:>8.0f}{ms[int(len(ms) * .95)]:>8.0f}{ram:>6.0f} MB{start:>6.1f}s", flush=True)
        if loud: print('\n'.join(wrong))
    except Exception as e: print(f'{os.path.basename(m)[:25]:26}{type(e).__name__}: {e}', e.read()[:300] if hasattr(e, 'read') else '', flush=True)
    finally: p.terminate(); p.wait()
