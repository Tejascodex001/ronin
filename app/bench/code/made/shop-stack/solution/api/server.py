import json, os, re
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse
import psycopg

def query(sql, *args):
    with psycopg.connect(host=os.environ["DB_HOST"], port=os.environ["DB_PORT"], user=os.environ["POSTGRES_USER"], password=os.environ["POSTGRES_PASSWORD"], dbname=os.environ["POSTGRES_DB"], connect_timeout=3) as c:
        return c.execute(sql, args).fetchall()

REPORT = """
SELECT c.name, count(*) AS orders, coalesce(sum(i.total), 0) AS total, coalesce(sum(p.paid), 0) AS paid
FROM customers c JOIN orders o ON o.customer_id = c.id
LEFT JOIN (SELECT order_id, sum(quantity * price) AS total FROM items GROUP BY 1) i ON i.order_id = o.id
LEFT JOIN (SELECT order_id, sum(amount) AS paid FROM payments GROUP BY 1) p ON p.order_id = o.id
WHERE o.status <> 'cancelled' AND o.placed_at >= %s::timestamp AT TIME ZONE 'Asia/Kolkata' AND o.placed_at < (%s::timestamp + interval '1 month') AT TIME ZONE 'Asia/Kolkata'
GROUP BY c.id, c.name ORDER BY total DESC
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
            if not re.fullmatch(r"\d{4}-(0[1-9]|1[0-2])", month):
                return self.answer(400, {"error": "month must be YYYY-MM"})
            try:
                rows = query(REPORT, month + "-01", month + "-01")
            except psycopg.OperationalError:
                return self.answer(503, {"error": "database not available"})
            return self.answer(200, [{"name": n, "orders": o, "total": t, "paid": p} for n, o, t, p in rows])
        self.answer(404, {"error": "not found"})

ThreadingHTTPServer(("0.0.0.0", 8080), Handler).serve_forever()
