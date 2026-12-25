# A pretend AI server for run.py. The name of the model picks what goes wrong. It writes down every request, so the tests can look at what Ronin sent.
import re, json, sys, time
from http.server import *

LOG, PORT, OTHER = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
D, E = '<｜DSML｜', '</｜DSML｜'
WHY = 'I should list the folder first, because the user wants to know what is in it. '

def plain(t):
    "A tool's answer without the marks the app puts around outside text."
    return re.sub(r'\[(Outside text \w+\.[^\n]*|End of outside text \w+)\]\n?', '', t)

class H(BaseHTTPRequestHandler):
    def log_message(s, *a): pass
    def note(s, body=None):
        with open(LOG, 'a') as f: f.write(json.dumps({'port': s.server.server_port, 'path': s.path, 'key': s.headers.get('Authorization') or s.headers.get('x-api-key'), 'body': body}) + '\n')
    def full(s, code, o, head={}):
        b = json.dumps(o).encode(); s.send_response(code); s.send_header('Content-Type', 'application/json'); s.send_header('Content-Length', str(len(b)))
        for k, v in head.items(): s.send_header(k, v)
        s.end_headers(); s.wfile.write(b)
    def do_GET(s):
        s.note()
        if s.path.startswith('/sleepy/') and sum(json.loads(l)['path'] == s.path for l in open(LOG)) == 1: time.sleep(4.5)   # a line that has to wake up first: only the first knock takes long
        if s.path.startswith('/redirect/'): return s.full(302, {}, {'Location': f'http://127.0.0.1:{OTHER}/v1/models'})
        if s.path.startswith('/locked/') and s.headers.get('Authorization') != 'Bearer made-up-key-abcdef': return s.full(401, {'error': {'message': f"Incorrect API key provided: {s.headers.get('Authorization')}"}})
        s.full(200, {'object': 'list', 'data': [{'id': 'good'}, {'id': 'sees', 'vision': True}, {'id': 'claude-x', 'display_name': 'Claude X', 'capabilities': {'image_input': {'supported': True}}}]})
    def sse(s): s.send_response(200); s.send_header('Content-Type', 'text/event-stream'); s.end_headers()
    def e(s, o): s.wfile.write(('data: ' + (o if isinstance(o, str) else json.dumps(o)) + '\n\n').encode()); s.wfile.flush()
    def d(s, delta=None, end=None): s.e({'choices': [{'index': 0, 'delta': delta or {}, 'finish_reason': end}]})
    def text(s, t, end='stop', n=3):
        for i in range(0, len(t), n): s.d({'content': t[i:i + n]})
        s.d(end=end); s.e('[DONE]')
    def call(s, name, args, why='', end='tool_calls', **extra):
        if why: s.d({'reasoning_content': why})
        a = args if isinstance(args, str) else json.dumps(args); s.d({'tool_calls': [{'index': 0, 'id': 'c1', 'type': 'function', 'function': {'name': name, 'arguments': ''}, **extra}]})
        for i in range(0, len(a), 5): s.d({'tool_calls': [{'index': 0, 'function': {'arguments': a[i:i + 5]}}]})
        s.d(end=end); s.e('[DONE]')
    def do_POST(s):
        b = json.loads(s.rfile.read(int(s.headers['Content-Length']))); s.note(b)
        if s.path.endswith('/messages'): return s.claude(b)
        k, ms = b['model'], b['messages']; u = max(i for i, m in enumerate(ms) if m['role'] == 'user' and not str(m['content']).startswith('(The app')); done = [m for m in ms[u:] if m['role'] == 'tool']
        folder = next((w for w in str(ms[u]['content']).split() if w.startswith('/')), '/tmp'); end = ' // '.join(plain(m['content'])[:90].replace('\n', ' ') for m in done)
        err = lambda c, t, **h: s.full(c, {'error': {'message': t}}, h)
        if s.path.startswith('/redirect/'): return s.full(307, {}, {'Location': f'http://127.0.0.1:{OTHER}/v1/chat/completions'})
        if s.path.startswith('/locked/') and s.headers.get('Authorization') != 'Bearer made-up-key-abcdef': return err(401, f"Incorrect API key provided: {s.headers.get('Authorization')}")
        if k == 'm401': return err(401, f"Incorrect API key provided: {s.headers.get('Authorization')}")
        if k == 'm429': return err(429, 'Rate limit reached')
        if k == 'm500' or k == 'dies' and done: return err(500, 'boom')
        if k in ('stumble', 'early', 'first') and (done or k != 'stumble'):   # half a question, a dead line, a server that starts again
            n = sum(json.loads(l)['body'] is not None and json.loads(l)['body']['model'] == k and json.loads(l)['body'].get('stream', False) for l in open(LOG)) - (k == 'stumble')   # the log starts empty for every test
            if n == 1: return err(400, 'incomplete request body')
            if n == 2 and k != 'early': s.close_connection = True; return s.connection.close()
            if n == 3 and k != 'early': return s.full(502, {'error': 'Bad Gateway'})
        if k == 'breaks' and done and not str(ms[-1]['content']).startswith('(The app'):   # the line dies in the middle of the answer
            s.send_response(200); s.send_header('Content-Type', 'text/event-stream'); s.send_header('Content-Length', '100000'); s.end_headers(); s.d({'content': 'The first half, '}); s.close_connection = True; time.sleep(.2); return s.connection.shutdown(2)
        if k == 'breaks' and done: s.sse(); return s.text('and the second half.')
        if k == 'busy' and done and not getattr(H, 'waited', 0): H.waited = 1; return err(429, 'slow down', **{'Retry-After': '1'})
        if k == 'notools': return err(400, 'registry/library/notools does not support tools')
        if k == 'fussy':
            if 'max_tokens' in b: return err(400, "Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead.")
            if 'reasoning_effort' in b: return err(400, 'Unrecognized request argument supplied: reasoning_effort')
            if 'temperature' in b: return err(400, "Unsupported value: 'temperature' does not support 0.4 with this model.")
            if b['max_completion_tokens'] > 8192: return err(400, 'max_tokens is too large: 16000. This model supports at most 8192 completion tokens')
        if k == 'tiny': return err(400, "This model's maximum context length is 4096 tokens. However, you requested 20000 tokens")
        if not b.get('stream'):
            why = sum(len(m.get('reasoning_content') or '') for m in ms) if k == 'reasons' else 0
            return s.full(200, {'choices': [{'message': {'role': 'assistant', 'content': 'ok'}, 'finish_reason': 'length'}], 'usage': {'prompt_tokens': 100 + why // 4}})
        if k == 'slow': time.sleep(4)
        s.sse(); args = {'path': folder}
        if b['tools'][0]['function']['name'] == 'ready' and not done:
            if b.get('tool_choice') == 'none': return s.text('Red' if 'image_url' in json.dumps(ms) and k == 'good' else 'I see no picture.')
            return s.text('Sure, I am ready!') if k == 'lazy' else s.call('ready', {})
        if k == 'script':   # the question itself says what to answer, turn by turn: words, or a tool with its arguments
            l = json.JSONDecoder().raw_decode(str(ms[u]['content']).split('SCRIPT ')[1])[0]; x = l[min(len(l) - 1, sum(m['role'] == 'assistant' for m in ms[u:]))]
            if x == 'THINK' or isinstance(x, list) and x[0] == 'THINK':   # thinks for a long time, unless asked not to think
                if b.get('reasoning_effort') == 'none': return s.text('Decided.') if x == 'THINK' else s.call(*x[1])
                try:
                    for _ in range(300): s.d({'reasoning_content': 'hm '}); time.sleep(.1)
                except OSError: return
                return s.text('Too late.')
            if x == 'ERR': s.wfile.write(b'data: {"error": {"message": "boom", "code": 500}}\n\n'); return
            if x == 'DIE': s.close_connection = True; return s.connection.shutdown(2)
            return s.text(x) if isinstance(x, str) else s.call(*x)
        if done or b.get('tool_choice') == 'none': return s.text(f'Finished: {end}')
        if k == 'halfdsml' and len(ms) > u + 1: return s.text('I stopped there.')
        if len(ms) > u + 1 and 'plain text' in str(ms[-1]['content']): return s.call('list_folder', args)
        dsml = f'{D}function_calls>\n{D}invoke name="list_folder">\n{D}parameter name="path" string="true">{folder}{E}parameter>\n{E}invoke>\n{E}function_calls>'
        if k == 'think': return s.text('<think>secret thoughts</think>Hello there.')
        if k in ('reasons', 'ignores', 'deepseek-x'): return s.call('list_folder', args, why=WHY)
        if k == 'gemini': return s.call('list_folder', args, extra_content={'google': {'thought_signature': 'SIG123'}})
        if k == 'dsml': return s.text('Let me look. ' + dsml)
        if k == 'hermes': return s.text('<tool_call>\n' + json.dumps({'name': 'list_folder', 'arguments': args}) + '\n</tool_call>')
        if k == 'qwen': return s.text(f'<tool_call>\n<function=list_folder>\n<parameter=path>\n{folder}\n</parameter>\n</function>\n</tool_call>')
        if k == 'glm': return s.text(f'<tool_call>list_folder\n<arg_key>path</arg_key>\n<arg_value>{folder}</arg_value>\n</tool_call>')
        if k == 'halfdsml': return s.text(dsml[:-60], end='length')
        if k == 'wrongname': return s.text('<tool_call>{"name": "launch_rockets", "arguments": {}}</tool_call>')
        if k == 'prose': return s.text('In that format a call starts with <tool_call> and ends with </tool_call>, that is all.')
        if k == 'fence': return s.text('Like this: `<tool_call>{"name": "list_folder", "arguments": {}}</tool_call>` and no more.')
        if k == 'comma': return s.call('list_folder', '{"path": "%s",}' % folder)
        if k == 'newline': return s.call('write_file', '{"path": "%s/two.txt", "text": "one\ntwo"}' % folder)
        if k == 'brace': return s.call('list_folder', '{"path": "%s"' % folder)
        if k == 'cut': return s.call('write_file', '{"path": "%s/cut.txt", "text": "half"' % folder, end='length')
        if k == 'cutword': return s.call('write_file', '{"path": "%s/cut.txt", "text": "hal' % folder)
        if k == 'nearname': return s.call('functions.ListFolder', args)
        if k == 'typo': return s.call('list_foldr', args)
        return s.call('list_folder', args) if '/' in str(ms[u]['content']).split(') ', 1)[-1] else s.text('Hello from the fake.')
    # Anthropic's own way of talking
    def claude(s, b):
        if b['model'] == 'claude-old' and 'thinking' in b: return s.full(400, {'type': 'error', 'error': {'type': 'invalid_request_error', 'message': 'adaptive thinking is not supported on this model'}})
        ms = b['messages']; last = ms[-1]['content']; done = [x for x in last if x['type'] == 'tool_result']; s.sse()
        if b['model'] == 'claude-no': s.e({'type': 'message_delta', 'delta': {'stop_reason': 'refusal'}}); return
        def block(i, start, *deltas):
            s.e({'type': 'content_block_start', 'index': i, 'content_block': start}); [s.e({'type': 'content_block_delta', 'index': i, 'delta': d}) for d in deltas]; s.e({'type': 'content_block_stop', 'index': i})
        s.e({'type': 'message_start', 'message': {'usage': {'input_tokens': 5}}})
        if done: block(0, {'type': 'text', 'text': ''}, {'type': 'text_delta', 'text': 'Finished: '}, {'type': 'text_delta', 'text': plain(done[0]['content'])[:90].replace('\n', ' ')})
        else:
            folder = next((w for w in last[-1]['text'].split() if w.startswith('/')), '/tmp'); name = b['tools'][0]['name'] if len(b['tools']) == 1 else 'list_folder'; a = json.dumps({'path': folder})
            block(0, {'type': 'thinking', 'thinking': '', 'signature': ''}, {'type': 'thinking_delta', 'thinking': WHY}, {'type': 'signature_delta', 'signature': 'SIG'}); block(1, {'type': 'text', 'text': ''}, {'type': 'text_delta', 'text': 'Looking.'})
            block(2, {'type': 'tool_use', 'id': 'toolu_1', 'name': name, 'input': {}}, {'type': 'input_json_delta', 'partial_json': a[:6]}, {'type': 'input_json_delta', 'partial_json': a[6:]})
        s.e({'type': 'message_delta', 'delta': {'stop_reason': 'end_turn' if done else 'tool_use'}}); s.e({'type': 'message_stop'})

import threading
threading.Thread(target=ThreadingHTTPServer(('127.0.0.1', OTHER), H).serve_forever, daemon=True).start()
ThreadingHTTPServer(('127.0.0.1', PORT), H).serve_forever()
