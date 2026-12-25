package main

import (
	"encoding/json"
	"net/http"
	"strings"
)

type In struct {
	PatientID int    `json:"patient_id"`
	VisitID   int    `json:"visit_id"`
	TestID    int    `json:"test_id"`
	DrugID    int    `json:"drug_id"`
	Qty       int    `json:"qty"`
	At        string `json:"at"`
	Reason    string `json:"reason"`
	Result    string `json:"result"`
}

func post(f func(http.ResponseWriter, *http.Request, In)) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		var in In
		if err := json.NewDecoder(r.Body).Decode(&in); err != nil {
			fail(w, err)
			return
		}
		f(w, r, in)
	}
}

func get(q string) http.HandlerFunc {
	return func(w http.ResponseWriter, _ *http.Request) { list(w, q) }
}

func modules(m *http.ServeMux) {
	m.HandleFunc("GET /api/lab/tests", auth(get("SELECT * FROM lab_tests ORDER BY name"), "clinician", "lab"))
	m.HandleFunc("GET /api/lab", auth(get("SELECT o.id,o.visit_id,pt.name AS patient,t.name,o.result FROM lab_orders o JOIN lab_tests t ON t.id=o.test_id JOIN visits v ON v.id=o.visit_id JOIN patients pt ON pt.id=v.patient_id ORDER BY o.result IS NOT NULL, o.id DESC LIMIT 100"), "clinician", "lab"))
	// The order and its charge are one statement, so neither exists without the other.
	m.HandleFunc("POST /api/lab", auth(post(func(w http.ResponseWriter, _ *http.Request, in In) {
		exec(w, `WITH o AS (INSERT INTO lab_orders(visit_id,test_id) VALUES($1,$2) RETURNING visit_id,test_id)
			INSERT INTO charges(visit_id,item,cents) SELECT o.visit_id,t.name,t.price_cents FROM o JOIN lab_tests t ON t.id=o.test_id`, in.VisitID, in.TestID)
	}), "clinician"))
	m.HandleFunc("PUT /api/lab/{id}", auth(post(func(w http.ResponseWriter, r *http.Request, in In) {
		if strings.TrimSpace(in.Result) == "" {
			http.Error(w, "result is required", 400)
			return
		}
		exec(w, "UPDATE lab_orders SET result=$1 WHERE id=$2 AND result IS NULL", in.Result, r.PathValue("id"))
	}), "lab"))
	m.HandleFunc("GET /api/appointments", auth(get("SELECT a.id,p.name,p.phone,a.at,a.reason FROM appointments a JOIN patients p ON p.id=a.patient_id WHERE a.at >= (now() AT TIME ZONE 'Africa/Nairobi')::date ORDER BY a.at LIMIT 100"), "reception", "clinician"))
	m.HandleFunc("POST /api/appointments", auth(post(func(w http.ResponseWriter, _ *http.Request, in In) {
		exec(w, "INSERT INTO appointments(patient_id,at,reason) VALUES($1,$2,$3)", in.PatientID, in.At, in.Reason)
	}), "reception"))
	m.HandleFunc("POST /api/stock", auth(post(func(w http.ResponseWriter, _ *http.Request, in In) {
		if in.Qty <= 0 {
			http.Error(w, "qty must be above zero", 400)
			return
		}
		exec(w, "UPDATE drugs SET stock=stock+$1 WHERE id=$2", in.Qty, in.DrugID)
	}), "pharmacist"))
	m.HandleFunc("GET /api/report", auth(get(`WITH d AS (SELECT (now() AT TIME ZONE 'Africa/Nairobi')::date AS day)
		SELECT (SELECT count(*) FROM visits,d WHERE (created AT TIME ZONE 'Africa/Nairobi')::date=day) AS visits_today,
		(SELECT coalesce(sum(cents),0) FROM payments,d WHERE (created AT TIME ZONE 'Africa/Nairobi')::date=day) AS collected_cents,
		(SELECT coalesce(sum(cents),0) FROM charges)-(SELECT coalesce(sum(cents),0) FROM payments) AS unpaid_cents,
		(SELECT count(*) FROM drugs WHERE stock<50) AS low_stock_drugs`), "admin"))
}
