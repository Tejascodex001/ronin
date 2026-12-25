#!/usr/bin/env python3
# A pretend `codex app-server`. RONIN-MODE is part of the file name, so one file plays all parts: good, old (no fence), rogue (runs its own shell), out (signed out).
import json, os, sys
mode = os.path.basename(sys.argv[0]).split('-')[-1]; log = open(os.path.join(os.path.dirname(os.path.abspath(sys.argv[0])), 'codex.log'), 'a')
def send(o): print(json.dumps(o), flush=True)
def done(status='completed', **k): send({'method': 'turn/completed', 'params': {'threadId': 't', 'turn': {'id': 'u', 'status': status, **k}}})
for line in sys.stdin:
    j = json.loads(line); log.write(line); log.flush(); m, i, p = j.get('method'), j.get('id'), j.get('params', {})
    if m == 'initialize': send({'id': i, 'result': {'userAgent': 'fake'}})
    elif m == 'account/read': send({'id': i, 'result': {'account': None if mode == 'out' else {'type': 'chatgpt', 'email': 'nobody@example.com', 'planType': 'plus'}, 'requiresOpenaiAuth': True}})
    elif m == 'model/list': send({'id': i, 'result': {'data': [{'model': 'gpt-fake', 'displayName': 'Fake', 'isDefault': True}]}})
    elif m == 'thread/start':
        if mode != 'old' and not p.get('developerInstructions'): send({'id': i, 'error': {'code': -32600, 'message': 'isolated dynamic tools require explicit baseInstructions and developerInstructions'}})
        else: send({'id': i, 'result': {'thread': {'id': 't'}}})
    elif m == 'turn/start':
        send({'id': i, 'result': {'turn': {'id': 'u'}}}); t = p['input'][0]['text']
        if mode == 'rogue': send({'method': 'item/started', 'params': {'item': {'type': 'commandExecution', 'command': 'ls'}}}); continue
        send({'method': 'item/agentMessage/delta', 'params': {'itemId': 'a', 'delta': 'Looking.'}})
        send({'id': 'x1', 'method': 'item/tool/call', 'params': {'threadId': 't', 'turnId': 'u', 'callId': 'c', 'tool': 'list_folder', 'arguments': {'path': next((w for w in t.split() if w.startswith('/')), '/tmp')}}})
    elif i == 'x1': send({'method': 'item/agentMessage/delta', 'params': {'itemId': 'b', 'delta': 'Finished: ' + j['result']['contentItems'][0]['text'][:90].replace('\n', ' ')}}); done()
