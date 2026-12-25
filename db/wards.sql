CREATE TABLE beds(id SERIAL PRIMARY KEY, ward TEXT NOT NULL, label TEXT NOT NULL, daily_cents BIGINT NOT NULL, UNIQUE(ward,label));
CREATE TABLE admissions(id SERIAL PRIMARY KEY, visit_id INT NOT NULL UNIQUE REFERENCES visits, bed_id INT NOT NULL REFERENCES beds,
 admitted TIMESTAMPTZ NOT NULL DEFAULT now(), discharged TIMESTAMPTZ, summary TEXT);
-- the database itself refuses two patients in one bed
CREATE UNIQUE INDEX one_patient_per_bed ON admissions(bed_id) WHERE discharged IS NULL;
INSERT INTO beds(ward,label,daily_cents) SELECT w,'B'||n,200000 FROM unnest(ARRAY['Male','Female','Paediatric']) w, generate_series(1,4) n;
