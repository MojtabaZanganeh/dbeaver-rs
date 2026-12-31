-- Disposable hosted-runner fixture; contains synthetic data and CI-only credentials.
CREATE ROLE ci_reader LOGIN PASSWORD 'disposable_reader_ci_only';
CREATE TABLE ci_accounts (
    account_id bigint NOT NULL,
    region text NOT NULL,
    balance numeric(38,9),
    display_name text,
    nullable_text text,
    empty_text text,
    payload bytea,
    PRIMARY KEY (account_id, region)
);
INSERT INTO ci_accounts VALUES
    (9223372036854775807, 'تهران', 12345678901234567890123456789.123456789,
     'سلام 👋', NULL, '', decode('00ff', 'hex')),
    (1, 'Shiraz', 10.000000001, 'Synthetic account', NULL, '', decode('', 'hex'));
CREATE TABLE "سفارش orders" (
    "شناسه id" integer PRIMARY KEY,
    account_id bigint NOT NULL,
    region text NOT NULL,
    "توضیح note" text DEFAULT 'یادداشت',
    amount numeric(38,9) NOT NULL,
    FOREIGN KEY (account_id, region) REFERENCES ci_accounts(account_id, region)
        ON UPDATE CASCADE ON DELETE RESTRICT
);
INSERT INTO "سفارش orders" VALUES
    (1, 9223372036854775807, 'تهران', 'سفارش آزمایشی', 42.123456789);
CREATE INDEX ci_orders_note_idx ON "سفارش orders" (lower("توضیح note") DESC)
    INCLUDE (region) WHERE amount > 0;
CREATE VIEW ci_orders_view AS SELECT "شناسه id", "توضیح note", amount FROM "سفارش orders";
CREATE SEQUENCE ci_sequence;
GRANT USAGE ON SCHEMA public TO ci_reader;
GRANT SELECT ON ALL TABLES IN SCHEMA public TO ci_reader;
GRANT USAGE, SELECT ON SEQUENCE ci_sequence TO ci_reader;

-- Separate synthetic schemas exercise same-name resolution and changing permissions.
CREATE SCHEMA "شما ""A,B""";
CREATE TABLE "شما ""A,B""".ci_accounts ("نام schema" text, amount bigint);
INSERT INTO "شما ""A,B""".ci_accounts VALUES ('دادهٔ شمای دوم', 42);
CREATE SCHEMA ci_schema_revoked;
CREATE TABLE ci_schema_revoked.ci_probe (id integer);
CREATE SCHEMA ci_hidden;
CREATE TABLE ci_hidden.ci_hidden_object (id integer);
GRANT USAGE ON SCHEMA "شما ""A,B""", ci_schema_revoked TO ci_reader;
GRANT SELECT ON ALL TABLES IN SCHEMA "شما ""A,B""", ci_schema_revoked TO ci_reader;
