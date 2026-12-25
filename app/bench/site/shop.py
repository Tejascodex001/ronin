"""A small web shop with faults in it, for the tests of test_site. shop.py PORT
Faults: /help is linked but missing; /about is wider than a phone; /offers throws an error; the total forgets the delivery cost;
an empty cart can be ordered; sign-up takes a mail without @ at phone size only."""
import html, json, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
HEAD = '<!doctype html><meta name=viewport content="width=device-width"><title>%s</title><nav><a href=/>Home</a> <a href=/about>About</a> <a href=/offers>Offers</a> <a href=/signup>Sign up</a> <a href=/cart>Cart</a> <a href=/help>Help</a> <a href=/logout>Log out</a></nav>'
STOCK = ['Apple', 'Pear', 'Plum']; notes, lock, hits = [], threading.Lock(), []
def page(path):
    if path == '/': return 'Tiny Shop', '<h1>Tiny Shop</h1>' + ''.join(f'<p><a href=/item/{i}>{n}</a>' for i, n in enumerate(STOCK * 4))
    if path.startswith('/item/'): n = STOCK[int(path[6:]) % 3]; return n, f'<h1>{n}</h1><button onclick="let c=JSON.parse(localStorage.c||\'[]\');c.push(\'{n}\');localStorage.c=JSON.stringify(c);document.getElementById(\'m\').textContent=\'In your cart\'">Add to cart</button><p id=m></p>'
    if path == '/about': return 'About', '<h1>About us</h1><div style="width:900px;background:#eee">We sell fruit since 1990.</div>'
    if path == '/offers': return 'Offers', '<h1>Offers</h1><script>showOffers()</script>'
    if path == '/signup': return 'Sign up', '''<h1>Sign up</h1><form onsubmit="event.preventDefault();const m=mail.value,ok=innerWidth<500?m:m.includes('@');out.textContent=!m?'Please give your mail':ok?'Welcome, '+m+(news.checked?' (with news)':'')+' from '+land.value:'That is not a mail address'">
      <label>Email <input id=mail></label> <label>Country <select id=land><option>India<option>Germany</select></label> <label><input type=checkbox id=news> Send me news</label> <button>Create account</button></form><p id=out></p>'''
    if path == '/cart': return 'Cart', '''<h1>Your cart</h1><ul id=l></ul><p>Delivery: 5</p><label>Total <input id=t readonly></label> <button id=o onclick="this.disabled=true;setTimeout(()=>out.textContent='Order sent',700)">Order</button><p id=out></p>
      <script>const c=JSON.parse(localStorage.c||'[]');l.innerHTML=c.map(x=>'<li>'+x+' 10</li>').join('')||'<li>Nothing yet</li>';t.value=c.length*10</script>'''
    if path == '/list': return 'Shared list', '''<h1>Shared list</h1><input aria-label=Note><button onclick="fetch('/add',{method:'POST',body:document.querySelector('input').value}).then(()=>location.reload())">Add note</button><button onclick="fetch('/clear',{method:'POST'}).then(()=>location.reload())">Clear</button><ul>''' + ''.join(f'<li>{html.escape(n)}</li>' for n in notes) + '</ul>'
class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def send(self, code, body, kind='text/html'): self.send_response(code); self.send_header('Content-Type', kind + '; charset=utf-8'); self.end_headers(); self.wfile.write(body.encode())
    def do_GET(self):
        hits.append(self.path)
        if self.path == '/hits': return self.send(200, json.dumps(hits), 'application/json')
        p = page(self.path); self.send(200, HEAD % p[0] + p[1]) if p else self.send(404, HEAD % 'Not found' + 'Nothing here')
    def do_POST(self):
        t = self.rfile.read(int(self.headers.get('Content-Length') or 0)).decode()
        with lock: notes.append(t) if self.path == '/add' else notes.clear()
        time.sleep(.2); self.send(200, 'ok')
if __name__ == '__main__': ThreadingHTTPServer(('127.0.0.1', int(sys.argv[1])), H).serve_forever()
