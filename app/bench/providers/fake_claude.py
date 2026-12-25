#!/usr/bin/env python3
# A pretend `claude -p` with stream-json. The end of the file name is the part it plays: ok, limit (at once), halfway (after one tool), out (signed out).
import json, os, sys
mode = os.path.basename(sys.argv[0]).split('-')[-1]; a = sys.argv; opt = lambda k: a[a.index(k) + 1] if k in a else ''
def send(o): print(json.dumps(o), flush=True)
def tool(i, method, **p): send({'type': 'control_request', 'request_id': str(i), 'request': {'subtype': 'mcp_message', 'server_name': 'ronin', 'message': {'jsonrpc': '2.0', 'id': i, 'method': method, 'params': p}}})
if mode == 'out': print('Invalid API key · Please run /login', file=sys.stderr); sys.exit(1)
def fail(): send({'type': 'result', 'is_error': True, 'result': "You've hit your usage limit"})
for l in sys.stdin:
    j = json.loads(l)
    if j['type'] == 'control_request' and j['request']['subtype'] == 'initialize': tool(1, 'tools/list')
    elif j['type'] == 'user':
        if mode == 'limit': fail(); continue
        if mode == 'halfway': tool(2, 'tools/call', name='list_folder', arguments={'path': '/tmp'}); continue
        send({'type': 'result', 'is_error': False, 'result': f"Claude here, {opt('--model')} {opt('--effort')}, got: " + j['message']['content'].replace('SCRIPT', '')[:1500]})
    elif j['type'] == 'control_response' and mode == 'halfway' and j['response'].get('request_id') == '2': fail()
