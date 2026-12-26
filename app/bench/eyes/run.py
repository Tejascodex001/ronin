"""How well a model points at things in a picture: asks for each spot, counts it right when the answer lies inside the thing.
   python3 run.py <folder of make.py> <name> <server address ending in /v1> [model] [--pixels] [--every n] [--at n] [--ahead]
   --ahead: the way Ronin does it with a model on this Mac. The picture is read first, on its own, and the time counted is only that of the question."""
import base64, collections, concurrent.futures as cf, json, math, pathlib, re, statistics, sys, time, urllib.request
a = [x for x in sys.argv[1:] if not x.startswith("--")]; opt = lambda n, d: int(sys.argv[sys.argv.index(n) + 1]) if n in sys.argv else d
a = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and sys.argv[i - 1] not in ("--every", "--at")]
d, name, url = pathlib.Path(a[0]), a[1], a[2]; model = a[3] if len(a) > 3 else "m"; px = "--pixels" in sys.argv; W, H = 1100, 720
spots = json.loads((d / "spots.json").read_text())[:: opt("--every", 1)]; pics = {w: base64.b64encode((d / f"{w}.jpg").read_bytes()).decode() for w in {s["window"] for s in spots}}
rule = f"in pixels; the picture is {W} by {H}" if px else "from 0 to 1000 on both axes, (0,0) is the top left and (1000,1000) the bottom right"
shape = {"type": "json_schema", "json_schema": {"name": "spot", "strict": True, "schema": {"type": "object", "properties": {"x": {"type": "integer"}, "y": {"type": "integer"}}, "required": ["x", "y"], "additionalProperties": False}}}
def post(path, q): return json.load(urllib.request.urlopen(urllib.request.Request(url.removesuffix("/v1") + path, json.dumps(q).encode(), {"Content-Type": "application/json"}), timeout=120))
seen = {"w": None}; reads = []
HEAD = "<|im_start|>user\n<|vision_start|><__media__><|vision_end|>This is a window on a computer.\n"
def ahead(s):
    if seen["w"] != s["window"]: t = time.time(); post("/completion", {"prompt": {"prompt_string": HEAD.replace("<|vision_start|><__media__><|vision_end|>", MARK), "multimodal_data": [pics[s["window"]]]}, "n_predict": 0, "cache_prompt": True}); reads.append(time.time() - t); seen["w"] = s["window"]
    t = time.time(); r = post("/completion", {"prompt": {"prompt_string": HEAD.replace("<|vision_start|><__media__><|vision_end|>", MARK) + f'Where do you click for: {s["ask"]}? Answer with the middle of it as JSON {{"x": .., "y": ..}}, {rule}.<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n', "multimodal_data": [pics[s["window"]]]}, "n_predict": 40, "temperature": 0, "cache_prompt": True, "json_schema": shape["json_schema"]["schema"]})
    return r["content"], time.time() - t
MARK = "<__media__>"
if "--ahead" in sys.argv: MARK = json.load(urllib.request.urlopen(url.removesuffix("/v1") + "/props", timeout=10)).get("media_marker", MARK)
def one(s):
    q = {"model": model, "temperature": 0, "max_tokens": 400, "response_format": shape, "chat_template_kwargs": {"enable_thinking": False}, "reasoning_effort": "none", "messages": [{"role": "user", "content": [{"type": "image_url", "image_url": {"url": "data:image/jpeg;base64," + pics[s["window"]]}}, {"type": "text", "text": f'This is a window on a computer. Where do you click for: {s["ask"]}? Answer with the middle of it as JSON {{"x": .., "y": ..}}, {rule}.'}]}]}
    if name.startswith("deepseek"): q.pop("chat_template_kwargs")
    else: q.pop("reasoning_effort")
    t = time.time()
    try:
        if "--ahead" in sys.argv: w, sec = ahead(s)
        else: r = json.load(urllib.request.urlopen(urllib.request.Request(url + "/chat/completions", json.dumps(q).encode(), {"Content-Type": "application/json"}), timeout=120)); w = r["choices"][0]["message"]["content"] or ""; sec = time.time() - t
    except Exception as e: w = f"{type(e).__name__} {e} {getattr(e, 'read', lambda: b'')()[:200]}"; sec = time.time() - t
    m = re.search(r'"x"\s*:\s*(\d+)\D+"y"\s*:\s*(\d+)', w); x, y, bw, bh = s["box"]
    if not m: return {**s, "ok": False, "off": None, "sec": sec, "said": w[:200]}
    p, q2 = int(m[1]), int(m[2]); p, q2 = (p, q2) if px else (p * W / 1000, q2 * H / 1000)
    return {**s, "ok": x <= p <= x + bw and y <= q2 <= y + bh, "off": round(math.hypot(p - x - bw / 2, q2 - y - bh / 2)), "sec": sec, "at": [round(p), round(q2)]}
began = time.time()
with cf.ThreadPoolExecutor(opt("--at", 1)) as p: got = list(p.map(one, spots))
(d / f"{name}.json").write_text(json.dumps(got, indent=0)); by = collections.defaultdict(list); [by[g["window"]].append(g["ok"]) for g in got]; off = [g["off"] for g in got if g["off"] is not None]; sec = sorted(g["sec"] for g in got)
print(f'{name}: {sum(g["ok"] for g in got)} of {len(got)} right; ' + ", ".join(f"{k} {sum(v)}/{len(v)}" for k, v in by.items()) + f'; off by {statistics.median(off) if off else "?"} px in the middle case; {statistics.median(sec):.2f} s each, slowest {sec[-1]:.2f}; all in {time.time()-began:.0f} s' + (f"; reading a picture ahead {statistics.median(reads):.2f} s" if reads else ""))
for g in got:
    if not g["ok"]: print("  wrong:", g["window"], "|", g["ask"], "|", g.get("at") or g["said"], "| box", g["box"])
