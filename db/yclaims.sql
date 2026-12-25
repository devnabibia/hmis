CREATE TABLE payers(id SERIAL PRIMARY KEY, name TEXT NOT NULL UNIQUE, kind TEXT NOT NULL CHECK(kind IN ('sha','private')));
INSERT INTO payers(name,kind) VALUES('SHA','sha'),('Private insurer (rename me)','private');
CREATE TABLE claims(id SERIAL PRIMARY KEY, visit_id INT NOT NULL REFERENCES visits, payer_id INT NOT NULL REFERENCES payers,
 member_no TEXT NOT NULL CHECK(member_no<>''), icd11 TEXT, status TEXT NOT NULL DEFAULT 'draft' CHECK(status IN ('draft','submitted','paid','rejected')),
 claimed_cents BIGINT, paid_cents BIGINT, note TEXT, created TIMESTAMPTZ DEFAULT now(), UNIQUE(visit_id,payer_id));
