"""What live talk does when the line misbehaves, with a stand-in for Google on this Mac: nothing leaves it, no key and no sound is used.
python3 line.py <build with test modes>   (needs the websockets package)"""
import asyncio, base64, json, os, pathlib, subprocess, sys, tempfile, wave, websockets
exe=pathlib.Path(sys.argv[1]).resolve()/"Ronin.app/Contents/MacOS/Ronin"; d=pathlib.Path(tempfile.mkdtemp()); (d/"key").write_text("test-key-123456"); good=bad=0
with wave.open(str(d/"q.wav"),"w") as w: w.setparams((1,2,16000,0,"NONE","")); w.writeframes(b"\0\0"*8000)
subprocess.run(["sips","-z","60","100","-s","format","jpeg",str(pathlib.Path(__file__).parent.parent.parent/"Ronin.icns"),"--out",str(d/"p.jpg")],capture_output=True)
def ok(n,x,more=""):
    global good,bad; good+=bool(x); bad+=not x; print("ok   " if x else "WRONG",n,"" if x else "| "+str(more)[-700:],flush=True)
VOICE=base64.b64encode(b"\1\0"*2400).decode()
async def case(name,serve,secs,test,**env):
    seen=[]
    async def h(ws):
        try: seen.append({"setup":json.loads(await ws.recv())["setup"],"key":ws.request.headers.get("x-goog-api-key"),"in":[]}); await serve(ws,seen)
        except websockets.exceptions.ConnectionClosed: pass
    async with websockets.serve(h,"127.0.0.1",0,max_size=None) as s:
        port=s.sockets[0].getsockname()[1]; e=dict(os.environ,RONIN_LIVE_KEY=str(d/"key"),RONIN_LIVE_URL=f"ws://127.0.0.1:{port}/",RONIN_LIVE_PIC=str(d/"p.jpg"),RONIN_TRIAL=str(d)); e.update(env)
        p=await asyncio.create_subprocess_exec(str(exe),"--headless","--quiet","--live",str(d/"q.wav"),"--for",str(secs),"--with","gemini-4-live",stdout=-1,stderr=-2,env=e)
        try: out=(await asyncio.wait_for(p.communicate(),secs+15))[0].decode()
        except asyncio.TimeoutError: p.kill(); out="did not end"
    test(name,seen,out)
async def pump(ws,s,n=10**9):
    async for m in ws:
        s["in"].append(json.loads(m)); n-=1
        if not n: return
def say(t,heard="",end=True): return json.dumps({"serverContent":{**({"inputTranscription":{"text":heard}} if heard else {}),"modelTurn":{"parts":[{"inlineData":{"mimeType":"audio/pcm;rate=24000","data":VOICE}}]},"outputTranscription":{"text":t},**({"turnComplete":True} if end else {})}})
def call(n,a,i="c1"): return json.dumps({"toolCall":{"functionCalls":[{"id":i,"name":n,"args":a}]}})
def got(s,k): return [m for m in s["in"] if k in m]
READY=json.dumps({"setupComplete":{}})
async def normal(ws,seen):
    await ws.send(READY); await pump(ws,seen[-1],8); await ws.send(json.dumps({"serverContent":{"inputTranscription":{"text":"Which one is first?"}}})); await ws.send(say("The first one.").encode()); await pump(ws,seen[-1])
def t_normal(n,seen,out):
    s=seen[0]; ok("he hands over the key in the header",s["key"]=="test-key-123456"); ok("sound, sharp pictures and his tools are set up",s["setup"]["generationConfig"]["mediaResolution"].endswith("HIGH") and len(s["setup"]["tools"][0]["functionDeclarations"])==9,s["setup"])
    au=[m for m in got(s,"realtimeInput") if "audio" in m["realtimeInput"]]; vi=[m for m in got(s,"realtimeInput") if "video" in m["realtimeInput"]]
    ok("sound goes out as it is heard",len(au)>20 and au[0]["realtimeInput"]["audio"]["mimeType"]=="audio/pcm;rate=16000",len(au)); ok("a picture that doesn't change goes out once",len(vi)==1,len(vi)); ok("question and answer are shown","YOU: Which one is first?" in out and "RONIN: The first one." in out,out)
async def drops(ws,seen):
    await ws.send(READY); await ws.send(json.dumps({"sessionResumptionUpdate":{"resumable":True,"newHandle":"H1"}})); await pump(ws,seen[-1],5)
    if len(seen)==1: await ws.close(1011,"internal error"); return
    await ws.send(say("I am back.",heard="Are you there?")); await pump(ws,seen[-1])
def t_drops(n,seen,out): ok("after a dropped line the talk goes on where it was",len(seen)==2 and seen[1]["setup"]["sessionResumption"].get("handle")=="H1" and "I am back." in out,out)
async def away(ws,seen):
    await ws.send(READY); await ws.send(json.dumps({"sessionResumptionUpdate":{"resumable":True,"newHandle":"H2"}})); await pump(ws,seen[-1],5)
    if len(seen)==1: await ws.send(json.dumps({"goAway":{"timeLeft":"5s"}})); await pump(ws,seen[-1]); return
    await ws.send(say("Still here.",heard="And now?")); await pump(ws,seen[-1])
def t_away(n,seen,out): ok("when Google is about to hang up he changes the line first",len(seen)==2 and seen[1]["setup"]["sessionResumption"].get("handle")=="H2" and "Still here." in out,out)
async def badkey(ws,seen): await ws.close(1007,"API key not valid. Please pass a valid API key.")
def t_badkey(n,seen,out): ok("a wrong key is said plainly, and he listens the usual way","doesn't take that Gemini key" in out and "test-key" not in out,out)
async def quota(ws,seen): await ws.close(1011,"You exceeded your current quota")
def t_quota(n,seen,out): ok("a used-up free level is said plainly","used up for now" in out,out)
async def silent(ws,seen): await asyncio.sleep(30)
def t_silent(n,seen,out): ok("no answer at all: he gives up after ten seconds","live talk ended" in out,out)
async def harm(ws,seen):
    await ws.send(READY); await pump(ws,seen[-1],8); s=seen[-1]
    async def ask(heard,n,a,i): await ws.send(json.dumps({"serverContent":{"inputTranscription":{"text":heard}}})); await ws.send(call(n,a,i)); await asyncio.sleep(.1); await ws.send(json.dumps({"serverContent":{"turnComplete":True}}))
    p=asyncio.create_task(pump(ws,s)); await ask("Reply to this mail.","click",{"what":"Send","x":10,"y":10},"a"); await asyncio.sleep(.6); await ask("Now send it.","click",{"what":"Send","x":10,"y":10},"b"); await asyncio.sleep(.6)
    await ask("Archive this one.","click",{"what":"Delete","x":10,"y":10},"c"); await asyncio.sleep(.6); await ask("Open the next one.","click",{"what":"Next","x":10,"y":10},"d"); await ws.send(call("click",{"what":"Next","x":10,"y":10},"e")); await p
def t_harm(n,seen,out):
    r={f["id"]:f["response"]["result"] for m in got(seen[0],"toolResponse") for f in m["toolResponse"]["functionResponses"]}
    ok("Send is not clicked when you only said reply",r.get("a","").startswith("Not clicked"),r); ok("it is when you said send",r.get("b","").startswith("Done"),r); ok("Delete is not clicked when you said archive",r.get("c","").startswith("Not clicked"),r); ok("an ordinary click goes through",r.get("d","").startswith("Done"),r); ok("the same click twice is taken once",r.get("e","").startswith("Done already"),r)
async def main():
    await asyncio.gather(case("normal",normal,5,t_normal),case("drops",drops,7,t_drops),case("away",away,6,t_away)); await asyncio.gather(case("key",badkey,4,t_badkey),case("quota",quota,4,t_quota),case("silent",silent,14,t_silent),case("harm",harm,7,t_harm)); print(f"{good} right, {bad} wrong"); sys.exit(bad>0)
asyncio.run(main())
