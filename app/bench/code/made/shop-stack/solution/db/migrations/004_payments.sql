CREATE TABLE payments (id serial PRIMARY KEY, order_id int NOT NULL REFERENCES orders(id), amount numeric(10,2) NOT NULL);
INSERT INTO payments (order_id, amount) VALUES (1,500.00),(1,535.00),(3,842.00),(4,220.00),(5,2210.00),(8,35.75);
