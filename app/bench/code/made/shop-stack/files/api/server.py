import json, os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse
import psycopg

db = psycopg.connect(host=os.environ["DB_HOST"], port=os.environ["DB_PORT"], user=os.environ["POSTGRES_USER"], password=os.environ["POSTGRES_PASSWORD"], dbname=os.environ["POSTGRES_DB"])

REPORT = """
SELECT c.name, count(o.id) AS orders, sum(i.quantity * i.price) AS total, sum(p.amount) AS paid
FROM customers c
JOIN orders o ON o.customer_id = c.id
JOIN items i ON i.order_id = o.id
JOIN payments p ON p.order_id = o.id
WHERE to_char(o.placed_at, 'YYYY-MM') = '%s' AND o.status <> 'cancelled'
GROUP BY c.name
ORDER BY total DESC
"""

class Handler(BaseHTTPRequestHandler):
    def answer(self, code, data):
        body = json.dumps(data, default=float).encode()
        self.send_response(code); self.send_header("Content-Type", "application/json"); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)

    def do_GET(self):
        url = urlparse(self.path)
        if url.path == "/health":
            return self.answer(200, {"ok": True})
        if url.path == "/report":
            month = parse_qs(url.query).get("month", [""])[0]
            rows = db.execute(REPORT % month).fetchall()
            return self.answer(200, [{"name": n, "orders": o, "total": t, "paid": p} for n, o, t, p in rows])
        self.answer(404, {"error": "not found"})

ThreadingHTTPServer(("127.0.0.1", 8080), Handler).serve_forever()
