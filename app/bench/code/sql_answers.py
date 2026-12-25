# Does optimize() ever change a query's answer? Random queries with outer joins, parentheses, CTEs and filters, compared in DuckDB.
import sys, random, itertools, collections
sys.path.insert(0, sys.argv[1]); import duckdb
from sqlglot.optimizer import optimize
import sqlglot; assert sqlglot.__file__.startswith(sys.argv[1]), sqlglot.__file__
con = duckdb.connect()
for s in ["CREATE TABLE customers (id INT)", "CREATE TABLE orders (id INT, customer_id INT)", "CREATE TABLE payments (order_id INT, amount INT)", "INSERT INTO customers VALUES (1),(2),(3)", "INSERT INTO orders VALUES (10,1),(20,2),(30,9)", "INSERT INTO payments VALUES (10,500),(20,5),(40,300)"]: con.execute(s)
schema = {"customers": {"id": "INT"}, "orders": {"id": "INT", "customer_id": "INT"}, "payments": {"order_id": "INT", "amount": "INT"}}
r = random.Random(7); J = ["JOIN", "LEFT JOIN", "RIGHT JOIN", "FULL JOIN"]
base = {"c": ("customers", "id", "id"), "o": ("orders", "id", "customer_id"), "p": ("payments", "order_id", "amount")}
def on(a, b):
    k = {frozenset("co"): {"c": "id", "o": "customer_id"}, frozenset("op"): {"o": "id", "p": "order_id"}, frozenset("cp"): {"c": "id", "p": "order_id"}}[frozenset(a + b)]
    return f"{a}.{k[a]} = {b}.{k[b]}"
def inner(k):
    t, x, y = base[k]; cols = f"{k}1.{x}" + (f", {k}1.{y}" if x != y else "")
    kind = r.choice(["plain", "filter", "sub", "join", "paren", "filter"])
    if kind == "plain": return f"SELECT {cols} FROM {t} AS {k}1"
    if kind == "filter": return f"SELECT {cols} FROM {t} AS {k}1 WHERE {k}1.{y} {r.choice(['>', '<', '<>'])} {r.choice([1, 2, 100])}"
    if kind == "sub": return f"SELECT {cols} FROM {t} AS {k}1 WHERE EXISTS (SELECT 1 FROM {t} AS x WHERE x.{y} < {k}1.{y})"
    o = r.choice([z for z in base if z != k]); c = on(k, o).replace(f"{k}.", f"{k}1.").replace(f"{o}.", f"{o}1."); j = f"{t} AS {k}1 {r.choice(J)} {base[o][0]} AS {o}1 ON {c}"
    return f"SELECT {cols} FROM ({j})" if kind == "paren" else f"SELECT {cols} FROM {j}"
def query():
    ks = r.sample(list(base), r.choice([2, 3, 3])); cte, src = [], {}
    for k in ks:
        w = r.choice(["table", "cte", "derived"])
        if w == "table": src[k] = f"{base[k][0]} AS {k}"
        elif w == "cte": cte.append(f"{k}w AS ({inner(k)})"); src[k] = f"{k}w AS {k}"
        else: src[k] = f"({inner(k)}) AS {k}"
    a, b = ks[:2]
    if len(ks) == 2: f = f"{src[a]} {r.choice(J)} {src[b]} ON {on(a, b)}"; f = f"({f})" if r.random() < .5 else f
    else:
        d = ks[2]
        f = f"{src[a]} {r.choice(J)} ({src[b]} {r.choice(J)} {src[d]} ON {on(b, d)}) ON {on(a, b)}" if r.random() < .5 else f"{src[a]} {r.choice(J)} {src[b]} ON {on(a, b)} {r.choice(J)} {src[d]} ON {on(b, d)}"
    return ("WITH " + ", ".join(cte) + " " if cte else "") + "SELECT " + ", ".join(f"{k}.{base[k][1]} AS {k}{i}" for i, k in enumerate(ks)) + f" FROM {f}" + (f" WHERE {ks[0]}.{base[ks[0]][1]} IS NOT NULL" if r.random() < .25 else "")
n = int(sys.argv[2]); out = collections.Counter(); show = []; merged = 0
for _ in range(n):
    q = query(); key = lambda x: sorted(map(repr, x)); want = key(con.sql(q).fetchall())
    try: opt = optimize(q, schema=schema, dialect="duckdb"); s = opt.sql("duckdb"); got = key(con.sql(s).fetchall()); merged += s.count("SELECT"); k = "same" if got == want else "DIFFERENT"
    except Exception as e: k = "crash " + type(e).__name__; s = str(e)[:100]
    out[k] += 1
    if k != "same" and len(show) < int(sys.argv[3]): show.append((k, q, s))
print(dict(out), "SELECTs left:", merged)
for x in show: print(*x, sep="\n  ")
# Another bug of the project, fixed later, spoils 23 of these queries, and one that is still open 3 more.
if len(sys.argv) > 4 and n - out["same"] > int(sys.argv[4]): sys.exit(1)
