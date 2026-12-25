CREATE TABLE lab_tests(id SERIAL PRIMARY KEY, name TEXT NOT NULL, price_cents BIGINT NOT NULL);
CREATE TABLE lab_orders(id SERIAL PRIMARY KEY, visit_id INT NOT NULL REFERENCES visits, test_id INT NOT NULL REFERENCES lab_tests, result TEXT, created TIMESTAMPTZ DEFAULT now());
CREATE TABLE appointments(id SERIAL PRIMARY KEY, patient_id INT NOT NULL REFERENCES patients, at TIMESTAMP NOT NULL, reason TEXT);
INSERT INTO lab_tests(name,price_cents) VALUES('Malaria rapid test',30000),('Full haemogram',80000),('Urinalysis',25000);
