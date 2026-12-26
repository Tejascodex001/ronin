#!/usr/bin/env python3
"""Does "listen only to me" tell people apart? Real people read out loud: for four of them, he learns the voice from one recording and then hears six sentences in a row, three of them by others. Two of the four are noisy.
app/bench/voice/run.py app/build-x <folder of LibriSpeech dev-clean-2>    The recordings: https://www.openslr.org/31/ (CC BY 4.0). No brain, no microphone, no loudspeaker. About a minute."""
import array, glob, math, os, random, re, subprocess, sys, tempfile, wave
exe = os.path.abspath(os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin')); R = sys.argv[2]; O = tempfile.mkdtemp(prefix='ronin-voice-'); random.seed(int(sys.argv[3]) if len(sys.argv) > 3 else 4)
def pcm(f):
    t = O + '/t.wav'; subprocess.run(['afconvert', '-f', 'WAVE', '-d', 'LEI16@16000', '-c', '1', f, t], check=True); w = wave.open(t); return array.array('h', w.readframes(w.getnframes()))
def save(n, x):
    w = wave.open(f'{O}/{n}.wav', 'w'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000); w.writeframes(x.tobytes()); w.close()
def noisy(x, db):
    r = math.sqrt(sum(v * v for v in x[::7]) / (len(x) // 7 + 1)) * 10 ** (-db / 20); y = 0; o = array.array('h')
    for v in x: y = .9 * y + random.gauss(0, 1) * .436; o.append(max(-32768, min(32767, int(v + y * r))))
    return o
def one(s, c):
    l = glob.glob(f'{R}/{s}/{c}/*.flac'); random.shuffle(l)
    for u in l:
        p = pcm(u)
        if 1.8 < len(p) / 16000 < 5: return p
    return p
people = sorted(s for s in os.listdir(R) if s.isdigit()); two = [s for s in people if len(os.listdir(f'{R}/{s}')) > 1]; runs = []
for k, own in enumerate(random.sample(two, 4)):
    ch = sorted(os.listdir(f'{R}/{own}')); x = array.array('h')
    for u in sorted(glob.glob(f'{R}/{own}/{ch[0]}/*.flac')):
        x += pcm(u)
        if len(x) > 16000 * 16: break
    save(f'own{k}', x); mix = array.array('h', [0] * 8000); plan = random.sample([1, 1, 1, 0, 0, 0], 6)
    for mine in plan: s = own if mine else random.choice([q for q in people if q != own]); mix += one(s, ch[1] if mine else os.listdir(f'{R}/{s}')[0]) + array.array('h', [0] * 48000)
    save(f'mix{k}', noisy(mix, 12) if k % 2 else mix)
    runs.append((own, k % 2, plan, subprocess.Popen([exe, '--quiet', '--owner', f'{O}/own{k}.wav', '--live', f'{O}/mix{k}.wav', '--for', str(int(len(mix) / 16000) + 4)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, cwd=O)))
own = [0, 0]; other = [0, 0]; odd = 0
for who, n, plan, p in runs:
    t = p.communicate(timeout=120)[0]; l = re.findall(r'^  (heard|not you)(?: \((-?[\d.]+)\))?: ', t, re.M); got = [int(a == 'heard') for a, _ in l]
    if 'owner: learned' not in t or len(got) != 6: odd += 1; print(who, 'other sentences than were said:', plan, got); continue
    for a, b in zip(plan, got): (own if a else other)[a == b] += 1
    print(who, 'noisy' if n else 'clear', 'said', plan, 'let in', got, [s for _, s in l if s])
print(f'your own sentences let in: {own[1]} of {sum(own)}. Of others kept out: {other[1]} of {sum(other)}.' + (f' {odd} recordings could not be judged.' if odd else ''))
