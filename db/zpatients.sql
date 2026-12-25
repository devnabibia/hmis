CREATE TABLE patient_changes(id SERIAL PRIMARY KEY, patient_id INT NOT NULL REFERENCES patients, previous JSONB NOT NULL, changed TIMESTAMPTZ DEFAULT now());
-- every answer is kept; the latest row per purpose is the current one
CREATE TABLE consents(id SERIAL PRIMARY KEY, patient_id INT NOT NULL REFERENCES patients, purpose TEXT NOT NULL CHECK(purpose<>''),
 given BOOL NOT NULL, recorded TIMESTAMPTZ DEFAULT now());
