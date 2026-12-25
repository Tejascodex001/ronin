"""Pretend services for run.py: an MCP server with its own sign-in server, on this Mac only. Each test makes its own, and turns on what should go wrong."""
import base64, hashlib, json, secrets, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, quote, urlencode, urlparse

NOW = '2026-07-28'; META = 'io.modelcontextprotocol/'

def tool(name, about='', read=None, props=None, need=(), **k):
    t = {'name': name, 'description': about, 'inputSchema': {'type': 'object', 'properties': props or {}, 'required': list(need)}}
    if read is not None: t['annotations'] = {'readOnlyHint': read}
    return {**t, **k}
TEXT = {'type': 'string', 'description': 'Some text'}
TOOLS = [tool('search_pages', 'Search pages by words.', True, {'query': TEXT}, ['query']), tool('create_page', 'Make a new page.', None, {'title': TEXT, 'body': TEXT, 'parent': TEXT}, ['title']), tool('send_mail', 'Send a message to somebody.', False, {'to': TEXT, 'text': TEXT}, ['to'])]

class World:
    """One pretend service. `o` holds what is special about it."""
    def __init__(self, tools=None, **o):
        self.tools = tools if tools is not None else list(TOOLS); self.o = o; self.log = []; self.calls = []; self.tokens = {}; self.codes = {}; self.refresh = {}; self.clients = {}; self.sessions = set(); self.revoked = []; self.closed = threading.Event(); self.answers = []; self.cancelled = []; self.asked = threading.Event()
        w = self
        class H(BaseHTTPRequestHandler):
            protocol_version = 'HTTP/1.1'
            def log_message(self, *a): pass
            def do_GET(self): w.go(self, 'GET', b'')
            def do_DELETE(self): w.go(self, 'DELETE', b'')
            def do_POST(self): w.go(self, 'POST', self.rfile.read(int(self.headers.get('Content-Length') or 0)))
        class S(ThreadingHTTPServer):
            daemon_threads = True
            def handle_error(self, *a): pass
        self.s = S(('127.0.0.1', 0), H); self.port = self.s.server_address[1]; self.base = f'http://127.0.0.1:{self.port}'; self.url = self.base + '/mcp'
        threading.Thread(target=self.s.serve_forever, daemon=True).start()

    def say(self, h, code, body=b'', kind='application/json', **head):
        if not isinstance(body, bytes): body = json.dumps(body).encode()
        h.send_response(code); h.send_header('Content-Type', kind); h.send_header('Content-Length', str(len(body)))
        for k, v in head.items(): h.send_header(k.replace('_', '-'), v)
        h.end_headers(); h.wfile.write(body)

    def go(self, h, how, body):
        p = urlparse(h.path); self.log.append({'how': how, 'path': h.path, 'head': {k.lower(): v for k, v in h.headers.items()}, 'body': body.decode(errors='replace')}); o = self.o
        try:
            if p.path == '/mcp': return self.mcp(h, how, body)
            if p.path == '/moved' and how == 'POST': return self.mcp(h, how, body)
            if p.path.startswith('/.well-known/oauth-protected-resource') and o.get('auth'): return self.say(h, 200, {'resource': o.get('resource', self.url), 'authorization_servers': [o.get('as', self.base)], 'scopes_supported': ['read', 'write']})
            if p.path == '/.well-known/oauth-authorization-server' and o.get('auth'):
                j = {'issuer': o.get('issuer', self.base), 'authorization_endpoint': self.base + '/authorize', 'token_endpoint': o.get('token_at', self.base + '/token'), 'revocation_endpoint': self.base + '/revoke', 'code_challenge_methods_supported': ['S256'], 'token_endpoint_auth_methods_supported': o.get('hows', ['none', 'client_secret_post']), 'scopes_supported': ['read', 'write', 'offline_access'], 'authorization_response_iss_parameter_supported': not o.get('no_iss')}
                if not o.get('no_register'): j['registration_endpoint'] = self.base + '/register'
                if o.get('no_pkce'): del j['code_challenge_methods_supported']
                return self.say(h, 200, j)
            if p.path == '/register':
                j = json.loads(body); c = 'client-' + secrets.token_hex(4); self.clients[c] = j; return self.say(h, 201, {**j, 'client_id': c})
            if p.path == '/authorize': return self.authorize(h, parse_qs(p.query))
            if p.path == '/token': return self.token(h, {k: v[0] for k, v in parse_qs(body.decode()).items()})
            if p.path == '/revoke': t = parse_qs(body.decode())['token'][0]; self.revoked.append(t); self.tokens.pop(t, None); self.refresh.pop(t, None); return self.say(h, 200)
            self.say(h, 404, b'nothing here', 'text/plain')
        except (BrokenPipeError, ConnectionResetError): self.closed.set()

    # Signing in
    def authorize(self, h, q):
        q = {k: v[0] for k, v in q.items()}; self.asked_for = q; code = secrets.token_hex(8); self.codes[code] = q; o = self.o
        a = {'state': q['state'], 'iss': o.get('says', self.base)}
        if o.get('no_iss') or o.get('hides_iss'): del a['iss']
        a.update({'error': 'access_denied'} if o.get('denies') else {'code': code}); self.say(h, 302, Location=q['redirect_uri'] + '?' + urlencode(a))
    def token(self, h, q):
        o = self.o; c = q.get('client_id'); basic = h.headers.get('Authorization', '')
        def no(e): self.say(h, 400, {'error': e, 'error_description': 'about ' + q.get('refresh_token', q.get('code', ''))})
        if o.get('secret') and q.get('client_secret') != o['secret'] and not basic: return no('invalid_client')
        if q.get('resource') != o.get('resource', self.url): return no('invalid_target')
        if q['grant_type'] == 'authorization_code':
            a = self.codes.pop(q['code'], None)
            if not a or a['client_id'] != c or a['redirect_uri'] != q['redirect_uri'] or base64.urlsafe_b64encode(hashlib.sha256(q['code_verifier'].encode()).digest()).decode().rstrip('=') != a['code_challenge'] or a['code_challenge_method'] != 'S256': return no('invalid_grant')
            scope = a.get('scope', '')
        else:
            if self.refresh.get(q['refresh_token']) is None: return no('invalid_grant')
            scope = self.refresh.pop(q['refresh_token'])   # each one works once
        t, r = 'secret-token-' + secrets.token_hex(12), 'secret-refresh-' + secrets.token_hex(12); life = o.get('life', 3600); self.tokens[t] = (time.time() + o.get('really', life), scope); self.refresh[r] = scope
        if o.get('slow_token'): time.sleep(o['slow_token'])
        self.say(h, 200, {'access_token': t, 'token_type': 'Bearer', 'expires_in': life, 'refresh_token': r, 'scope': scope})

    # MCP
    def mcp(self, h, how, body):
        o = self.o; t = h.headers.get('Authorization', '').removeprefix('Bearer ')
        if o.get('auth'):
            ok = t == o['key'] if o.get('key') else t in self.tokens and self.tokens[t][0] > time.time()
            if not ok: return self.say(h, 401, b'', WWW_Authenticate=f'Bearer resource_metadata="{self.base}/.well-known/oauth-protected-resource/mcp", scope="read"')
        if how == 'DELETE': self.sessions.discard(h.headers.get('Mcp-Session-Id')); return self.say(h, 200)
        if how != 'POST': return self.say(h, 405)
        m = json.loads(body); n = m.get('id'); what = m.get('method'); p = m.get('params') or {}
        if o.get('sends_on') and what == 'tools/call': return self.say(h, o.get('code', 307), Location=o['sends_on'])
        if o.get('moves') and h.path == '/mcp': return self.say(h, 308, Location='/moved')
        def err(c, t, code=400, **d): self.say(h, code, {'jsonrpc': '2.0', 'id': n, 'error': {'code': c, 'message': t, 'data': d}})
        if what is None: self.answers.append(m); return self.say(h, 202)
        if o.get('old'):   # the MCP from before, with a greeting and a session
            if what == 'initialize':
                s = secrets.token_hex(6); self.sessions.add(s); return self.say(h, 200, {'jsonrpc': '2.0', 'id': n, 'result': {'protocolVersion': o['old'], 'capabilities': {'tools': {}}, 'serverInfo': {'name': 'old', 'version': '1'}}}, Mcp_Session_Id=s)
            s = h.headers.get('Mcp-Session-Id')
            if not s: return self.say(h, 400, b'no session', 'text/plain')
            if s not in self.sessions: return self.say(h, 404, b'', 'text/plain')
            if h.headers.get('MCP-Protocol-Version') != o['old']: return self.say(h, 400, b'version', 'text/plain')
            if what == 'notifications/cancelled': self.cancelled.append(p); return self.say(h, 202)
            if n is None: return self.say(h, 202)
        else:
            meta = p.get('_meta') or {}
            if h.headers.get('MCP-Protocol-Version') != NOW or h.headers.get('Mcp-Method') != what or meta.get(META + 'protocolVersion') != NOW or META + 'clientInfo' not in meta or META + 'clientCapabilities' not in meta: return err(-32020, 'headers')
            if what == 'tools/call' and h.headers.get('Mcp-Name') != p['name']: return err(-32020, 'name')
            if what == 'server/discover': return self.say(h, 200, {'jsonrpc': '2.0', 'id': n, 'result': {'resultType': 'complete', 'supportedVersions': o.get('versions', [NOW]), 'capabilities': {'tools': {}}}})
        if what == 'tools/list':
            size = o.get('page', 1000); at = int(p.get('cursor') or 0); r = {'tools': self.tools[at:at + size]}
            if at + size < len(self.tools): r['nextCursor'] = str(at + size)
            return self.answer(h, n, r)
        if what == 'tools/call': return self.call(h, n, p, t)
        err(-32601, 'no such method', 404)
    def call(self, h, n, p, token):
        o = self.o; name, a = p['name'], p.get('arguments') or {}; self.calls.append((name, a, {k.lower(): v for k, v in h.headers.items()})); text = o.get('says_back', f'did {name} with {json.dumps(a, sort_keys=True)}')
        if o.get('needs') and o['needs'] not in self.tokens[token][1].split(): return self.say(h, 403, b'', WWW_Authenticate=f'Bearer error="insufficient_scope", scope="{o["needs"]}"')
        if name == 'slow_look':
            self.asked.set(); h.send_response(200); h.send_header('Content-Type', 'text/event-stream'); h.send_header('Connection', 'close'); h.end_headers()
            for _ in range(200): h.wfile.write(b': waiting\n\n'); h.wfile.flush(); time.sleep(.1)
            return
        if name == 'hang_up': h.close_connection = True; h.connection.shutdown(2); return
        if name == 'silent': time.sleep(5); return
        if name == 'breaks': return self.say(h, 500, b'oh no', 'text/plain')
        if name == 'big_look': text = 'x' * a.get('size', 100)
        if name == 'echo_key': text = 'your key is ' + token
        if name == 'ask_first' and o.get('old'):   # asks in the middle of the stream
            h.send_response(200); h.send_header('Content-Type', 'text/event-stream'); h.send_header('Connection', 'close'); h.end_headers()
            q = {'jsonrpc': '2.0', 'id': 'q1', 'method': 'elicitation/create', 'params': {'message': 'Really post it?', 'requestedSchema': o.get('form', {'type': 'object', 'properties': {}})}}; h.wfile.write(f'data: {json.dumps(q)}\n\n'.encode()); h.wfile.flush()
            for _ in range(100):
                if self.answers: break
                time.sleep(.05)
            text = 'answer ' + json.dumps(self.answers[-1].get('result') if self.answers else None); h.wfile.write(f'data: {json.dumps({"jsonrpc": "2.0", "id": n, "result": {"content": [{"type": "text", "text": text}]}})}\n\n'.encode()); return
        if name == 'ask_first':
            if 'inputResponses' not in p: return self.answer(h, n, {'resultType': 'input_required', 'requestState': 'st', 'inputRequests': {'sure': {'method': 'elicitation/create', 'params': {'mode': 'form', 'message': 'Really post it?', 'requestedSchema': o.get('form', {'type': 'object', 'properties': {}})}}}})
            assert p['requestState'] == 'st'; text = 'answer ' + json.dumps(p['inputResponses']['sure'])
        self.answer(h, n, {'content': o.get('content') or [{'type': 'text', 'text': text}], 'isError': name == 'fails'})
    def answer(self, h, n, r):
        m = {'jsonrpc': '2.0', 'id': n, 'result': r if self.o.get('old') else {'resultType': 'complete', **r}}
        if not self.o.get('sse'): return self.say(h, 200, m)
        # A stream with everything in it that a careless reader trips over: comments, a ping, news, line ends of both kinds and an answer cut over two lines.
        h.send_response(200); h.send_header('Content-Type', 'text/event-stream; charset=utf-8'); h.send_header('Connection', 'close'); h.end_headers(); nl = '\r\n' if self.o['sse'] == 'crlf' else '\n'
        t = json.dumps(m, ensure_ascii=False); i = t.index(',') + 1; s = f': hello{nl}{nl}id: 1{nl}data:{nl}{nl}event: message{nl}data: {{"jsonrpc":"2.0","method":"notifications/message","params":{{"data":"news"}}}}{nl}{nl}data: {{"jsonrpc":"2.0","id":"p1","method":"ping"}}{nl}{nl}data: {t[:i]}{nl}data: {t[i:]}{nl}{nl}'.encode()
        for k in range(0, len(s), 37 if len(s) < 5000 else 60_000): h.wfile.write(s[k:k + (37 if len(s) < 5000 else 60_000)]); h.wfile.flush()
        time.sleep(1.5 if self.o.get('lingers') else 0)

class Brain:
    """A pretend model: does the calls it was given one after the other, then says what the last one answered."""
    def __init__(self, *calls):
        self.seen = []; b = self
        class H(BaseHTTPRequestHandler):
            protocol_version = 'HTTP/1.1'
            def log_message(self, *a): pass
            def do_GET(self): self.reply({'data': []})
            def do_POST(self):
                j = json.loads(self.rfile.read(int(self.headers['Content-Length']))); n = sum(1 for m in j['messages'] if m['role'] == 'tool'); b.seen.append(j)
                if not j.get('stream'): return self.reply({'choices': [{'message': {'content': 'ok'}, 'finish_reason': 'stop'}]})
                d = {'tool_calls': [{'index': 0, 'id': f'c{n}', 'function': {'name': calls[n][0], 'arguments': json.dumps(calls[n][1])}}]} if n < len(calls) else {'content': 'Finished: ' + str(j['messages'][-1]['content'])[:300]}
                s = f'data: {json.dumps({"choices": [{"delta": d, "finish_reason": None}]})}\n\ndata: [DONE]\n\n'.encode(); self.send_response(200); self.send_header('Content-Type', 'text/event-stream'); self.send_header('Content-Length', str(len(s))); self.end_headers(); self.wfile.write(s)
            def reply(self, j): s = json.dumps(j).encode(); self.send_response(200); self.send_header('Content-Type', 'application/json'); self.send_header('Content-Length', str(len(s))); self.end_headers(); self.wfile.write(s)
        self.s = ThreadingHTTPServer(('127.0.0.1', 0), H); self.s.daemon_threads = True; self.url = f'http://127.0.0.1:{self.s.server_address[1]}/v1'; threading.Thread(target=self.s.serve_forever, daemon=True).start()
