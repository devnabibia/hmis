CREATE EXTENSION IF NOT EXISTS pgcrypto;
CREATE TABLE users(id SERIAL PRIMARY KEY, username TEXT NOT NULL UNIQUE, pass_hash TEXT NOT NULL,
 role TEXT NOT NULL CHECK(role IN ('admin','reception','clinician','lab','pharmacist','cashier')),
 active BOOL NOT NULL DEFAULT true, failed INT NOT NULL DEFAULT 0, locked_until TIMESTAMPTZ);
CREATE TABLE sessions(token_hash TEXT PRIMARY KEY, user_id INT NOT NULL REFERENCES users, expires TIMESTAMPTZ NOT NULL);
CREATE TABLE audit(id BIGSERIAL PRIMARY KEY, username TEXT, method TEXT, path TEXT, status INT, at TIMESTAMPTZ DEFAULT now());
