PRAGMA foreign_keys = ON;
CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, email TEXT NOT NULL, city TEXT NOT NULL, plan TEXT NOT NULL, status TEXT NOT NULL, revenue_cents INTEGER NOT NULL);
INSERT INTO customers VALUES
(1, 'Sara Ahmadi', 'sara@example.com', 'Tehran', 'Enterprise', 'Active', 2450000),
(2, 'Alex Morgan', 'alex@example.com', 'London', 'Pro', 'Active', 1825000),
(3, 'Nima Karimi', 'nima@example.com', 'Shiraz', 'Enterprise', 'Active', 3160000),
(4, 'Emma Wilson', 'emma@example.com', 'Berlin', 'Starter', 'Pending', 420000),
(5, 'علی رضایی', 'ali@example.com', 'تهران', 'Pro', 'Active', 975000),
(6, 'Mina Rahimi', 'mina@example.com', 'Isfahan', 'Pro', 'Active', 1280000);
CREATE TABLE orders (id INTEGER PRIMARY KEY, customer_id INTEGER NOT NULL REFERENCES customers(id), total_cents INTEGER NOT NULL, created_at TEXT NOT NULL);
INSERT INTO orders VALUES (101,1,125000,'2026-12-20'), (102,3,89000,'2026-12-22'), (103,5,34000,'2026-12-24');
CREATE VIEW customer_summary AS SELECT c.name, c.city, count(o.id) AS orders, coalesce(sum(o.total_cents),0) AS total_cents FROM customers c LEFT JOIN orders o ON c.id=o.customer_id GROUP BY c.id;
