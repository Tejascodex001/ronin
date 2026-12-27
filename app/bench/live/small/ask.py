import base64,json,sys,time,urllib.request as u
# t4.py <port> <name> <audio|both|text> [pic|nopic]
port,name,mode=sys.argv[1:4]; import os,re; W=os.environ.get("W","w4"); pic=(sys.argv[4:] or [W+"/small.jpg"])[0]
b64=lambda f:base64.b64encode(open(f,"rb").read()).decode(); scr=open(W+"/screen.txt").read()
def f(n,d,p,r): return {"type":"function","function":{"name":n,"description":d,"parameters":{"type":"object","properties":p,"required":r}}}
s=lambda d:{"type":"string","description":d}; n={"type":"integer","description":"Its number in the list"}
T=[f("click","One small step in the window: opens an item that is in view, presses a button, picks a place in a list.",{"number":n},["number"]),
f("show","Draws a circle around one thing. For every question where something is or how something is done here. Nothing is clicked.",{"number":n,"say":s("One short sentence: what to do there")},["number","say"]),
f("type_text","Types where the cursor is.",{"text":s("Exactly what to type")},["text"]),
f("scroll","Scrolls the window.",{"direction":s("up or down")},["direction"]),
f("do_job","Hands work to your strong half: writing or answering mails and letters, sums and comparing prices, timers, calendar, files, the web, other apps, anything of several steps.",{"job":s("What is wanted, in the user's words")},["job"]),
f("not_for_me","For talk that is not meant for you: people talking to each other, family, a phone call.",{},[])]
SYS=open("rules.txt").read()
G=r"""root ::= "{\"do\":" step "}"
step ::= "\"answer\",\"text\":" str | "\"click\",\"what\":" str | "\"show\",\"what\":" str ",\"text\":" str | "\"type\",\"text\":" str | "\"scroll\",\"text\":" ("\"up\"" | "\"down\"") | "\"stop\"" | "\"job\",\"text\":" str | "\"quiet\""
num ::= [1-9] [0-9]? [0-9]?
str ::= "\"" ([^"\\\x00-\x1F] | "\\" ["\\/bfnrt]){1,300} "\""
"""
def ask(i,q):
    c=[{"type":"input_audio","input_audio":{"data":b64(f"{W}/{i}.wav"),"format":"wav"}}] if i and mode!="text" else []
    if mode!="audio": c.append({"type":"text","text":(f'(The recogniser heard: "{q}")' if mode=="both" else q)})
    pm=([{"type":"image_url","image_url":{"url":"data:image/jpeg;base64,"+b64(pic)}}] if pic!="nopic" else [])+[{"type":"text","text":"(The app: this is the user's screen now, and the list of what is in the window.)\n"+scr}]
    m=[{"role":"system","content":SYS},{"role":"user","content":pm}]+([{"role":"assistant","content":"I see it."},{"role":"user","content":c}] if i else [])
    t=time.time(); first=0; txt="";calls={}
    r=u.urlopen(u.Request(f"http://127.0.0.1:{port}/v1/chat/completions",json.dumps({"messages":m,"grammar":gram(q) if i else G,"temperature":0,"max_tokens":90 if i else 1,"stream":True,"cache_prompt":True}).encode(),{"Content-Type":"application/json"}),timeout=100)
    for l in r:
        l=l.decode().strip()
        if not l.startswith("data: ") or l=="data: [DONE]": continue
        d=(json.loads(l[6:]).get("choices") or [{}])[0].get("delta",{})
        if d.get("content") or d.get("tool_calls"): first=first or time.time()-t
        txt+=d.get("content") or ""
        for c in d.get("tool_calls") or []:
            k=calls.setdefault(c["index"],["",""]); k[0]+=c["function"].get("name") or ""; k[1]+=c["function"].get("arguments") or ""
    return first,time.time()-t,txt.strip(),list(calls.values())
I=[(m[0],m[1]) for m in re.findall(r"(?m)^\[(\d+)\] (.*)$",scr)]
def norm(x): return set(re.findall(r"[a-z0-9]+",x.lower()))
def find(w):
    a=norm(w); best=(0,"0")
    for n,l in I:
        b=norm(l); k=len(a&b); v=2*k/(len(a)+len(b)) if k else 0
        if a and a<=b: v+=.5
        if v>best[0]: best=(v,n)
    return best[1]
def steps(q):
    l=q.lower()
    if re.match(r"(where\b|how (do|can|would|could) (i|we)\b|show me (where|how)\b)",l): return ["show"]
    if re.match(r"(what|which|who|whose|when|why|how|is|are|was|were|does|did|do|has|have|tell me|read)\b",l): return ["answer","job","quiet"]
    if re.match(r"(no\W*)?(stop|wait|hold on|cancel)\W*$",l): return ["stop"]
    return ["click","type","scroll","job","quiet"]
def gram(q):
    l=steps(q); parts=[p.strip() for p in G.split("step ::= ")[1].split("\nnum")[0].split(" | ")]
    parts=[]; body=G.split("step ::= ")[1].split("\nnum")[0]
    rule={"answer":'"\\"answer\\",\\"text\\":" str',"click":'"\\"click\\",\\"what\\":" str',"show":'"\\"show\\",\\"what\\":" str ",\\"text\\":" str',"type":'"\\"type\\",\\"text\\":" str',"scroll":'"\\"scroll\\",\\"text\\":" ("\\"up\\"" | "\\"down\\"")',"stop":'"\\"stop\\""',"job":'"\\"job\\",\\"text\\":" str',"quiet":'"\\"quiet\\""'}
    return G.split("step ::= ")[0]+"step ::= "+" | ".join(rule[x] for x in l)+"\nnum"+G.split("\nnum")[1]
t0=time.time(); ask(0,""); print(f"{name}: a new screen {time.time()-t0:.1f} s"); ok=0; fs=[]; al=[]; L=[l.split("|") for l in open(W+"/list.txt").read().split("\n")]
for i,q,k in L:
    a,z,t,c=ask(int(i),q); fs.append(a); al.append(z); kind=k.split(":")[0]; got=(c[0][0]+" "+c[0][1] if c else "")+(" + "+t if t and c else t)
    try: o=json.loads(t)
    except Exception: o={}
    d,num,x=o.get("do"),find(o.get("what","")) if o.get("what") else "0",o.get("text","")
    if d=="click" and re.match(r"(?i)where\b|how (?:do|can|would) (?:i|we)\b",q): d="show"
    if kind=="say": good=d=="answer" and any(y in x.lower() for y in k[4:].split(";"))
    elif kind in("click","show"): good=d==kind and num==k.split(":")[1]
    else: good=d=={"do_job":"job"}.get(kind,kind)
    ok+=good
    if not good: print("  WRONG",q,"["+k+"] ->",got[:130].replace("\n"," / "))
fs.sort(); al.sort(); print(f"{name}: {ok} of {len(L)}, first {fs[len(fs)//2]:.2f} s, whole {al[len(al)//2]:.2f} s, slowest {al[-1]:.2f} s")
