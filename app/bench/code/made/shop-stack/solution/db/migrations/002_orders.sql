CREATE TABLE orders (id serial PRIMARY KEY, customer_id int NOT NULL REFERENCES customers(id), placed_at timestamptz NOT NULL, status text NOT NULL DEFAULT 'open');
INSERT INTO orders (customer_id, placed_at, status) VALUES
 (1, '2026-11-03 10:00+05:30', 'done'), (1, '2026-11-20 12:00+05:30', 'open'), (2, '2026-11-05 09:00+05:30', 'done'), (2, '2026-11-06 09:00+05:30', 'cancelled'),
 (3, '2026-11-30 23:30+05:30', 'done'), (3, '2026-12-01 01:00+05:30', 'done'), (4, '2026-11-01 02:00+05:30', 'done'), (4, '2026-10-31 23:00+05:30', 'done');
