CREATE TABLE patients(id SERIAL PRIMARY KEY, name TEXT NOT NULL, phone TEXT, sex TEXT, dob DATE, created TIMESTAMPTZ DEFAULT now());
CREATE TABLE visits(id SERIAL PRIMARY KEY, patient_id INT NOT NULL REFERENCES patients, status TEXT NOT NULL DEFAULT 'waiting',
 temp_c REAL, bp TEXT, weight_kg REAL, notes TEXT, diagnosis TEXT, created TIMESTAMPTZ DEFAULT now());
CREATE TABLE drugs(id SERIAL PRIMARY KEY, name TEXT NOT NULL, price_cents BIGINT NOT NULL, stock INT NOT NULL CHECK(stock>=0));
CREATE TABLE prescriptions(id SERIAL PRIMARY KEY, visit_id INT NOT NULL REFERENCES visits, drug_id INT NOT NULL REFERENCES drugs,
 qty INT NOT NULL CHECK(qty>0), instructions TEXT, dispensed BOOL NOT NULL DEFAULT false);
CREATE TABLE charges(id SERIAL PRIMARY KEY, visit_id INT NOT NULL REFERENCES visits, item TEXT NOT NULL, cents BIGINT NOT NULL);
CREATE TABLE payments(id SERIAL PRIMARY KEY, visit_id INT NOT NULL REFERENCES visits, cents BIGINT NOT NULL CHECK(cents>0), method TEXT NOT NULL, created TIMESTAMPTZ DEFAULT now());
INSERT INTO drugs(name,price_cents,stock) VALUES('Paracetamol 500mg tab',500,1000),('Amoxicillin 500mg cap',1500,500),('ORS sachet',3000,200);
