package main

import (
	"database/sql"
	"encoding/json"
	"log"
	"net/http"
	"os"
	"strings"

	_ "github.com/jackc/pgx/v5/stdlib"
)

var db *sql.DB

func list(w http.ResponseWriter, q string, args ...any) {
	var out []byte
	if err := db.QueryRow("SELECT coalesce(json_agg(t),'[]') FROM ("+q+") t", args...).Scan(&out); err != nil {
		fail(w, err)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	w.Write(out)
}

func fail(w http.ResponseWriter, err error) {
	log.Print(err)
	http.Error(w, "request failed, check the values", http.StatusBadRequest)
}

type Body struct {
	Name, Phone, Sex, Dob, BP, Notes, Diagnosis, Instructions string
	PatientID                                                 int     `json:"patient_id"`
	DrugID                                                    int     `json:"drug_id"`
	Qty                                                       int     `json:"qty"`
	Temp                                                      float64 `json:"temp_c"`
	Weight                                                    float64 `json:"weight_kg"`
}

func read(w http.ResponseWriter, r *http.Request) (b Body, ok bool) {
	if err := json.NewDecoder(r.Body).Decode(&b); err != nil {
		fail(w, err)
		return b, false
	}
	return b, true
}

func addPatient(w http.ResponseWriter, r *http.Request) {
	if b, ok := read(w, r); ok {
		if strings.TrimSpace(b.Name) == "" {
			http.Error(w, "name is required", 400)
			return
		}
		exec(w, "INSERT INTO patients(name,phone,sex,dob) VALUES($1,$2,$3,NULLIF($4,'')::date)", b.Name, b.Phone, b.Sex, b.Dob)
	}
}

// Data-modifying statements must sit in a top-level WITH, so these use Exec.
func exec(w http.ResponseWriter, q string, args ...any) {
	res, err := db.Exec(q, args...)
	if err != nil {
		fail(w, err)
		return
	}
	if n, _ := res.RowsAffected(); n == 0 {
		http.Error(w, "nothing changed, check the values", 409)
		return
	}
	w.Write([]byte(`{"ok":true}`))
}

func consult(w http.ResponseWriter, r *http.Request) {
	b, ok := read(w, r)
	if !ok {
		return
	}
	tx, err := db.Begin()
	if err != nil {
		fail(w, err)
		return
	}
	defer tx.Rollback()
	id := r.PathValue("id")
	res, err := tx.Exec("UPDATE visits SET notes=$1,diagnosis=$2,status='consulted' WHERE id=$3 AND status IN ('waiting','triaged')", b.Notes, b.Diagnosis, id)
	if err != nil {
		fail(w, err)
		return
	}
	if n, _ := res.RowsAffected(); n == 0 {
		http.Error(w, "visit not found or already consulted", 409)
		return
	}
	_, err = tx.Exec("INSERT INTO charges(visit_id,item,cents) SELECT $1,'Consultation',cents FROM settings WHERE key='consultation_fee'", id)
	if err == nil && b.DrugID > 0 {
		_, err = tx.Exec("INSERT INTO prescriptions(visit_id,drug_id,qty,instructions) VALUES($1,$2,$3,$4)", id, b.DrugID, b.Qty, b.Instructions)
	}
	if err == nil {
		err = tx.Commit()
	}
	if err != nil {
		fail(w, err)
		return
	}
	w.Write([]byte(`{"ok":true}`))
}

func main() {
	var err error
	if db, err = sql.Open("pgx", os.Getenv("DATABASE_URL")); err != nil {
		log.Fatal(err)
	}
	m := http.NewServeMux()
	m.HandleFunc("POST /api/patients", auth(addPatient, "reception"))
	m.HandleFunc("GET /api/patients", auth(func(w http.ResponseWriter, r *http.Request) {
		list(w, "SELECT * FROM patients WHERE name ILIKE '%'||$1||'%' OR phone ILIKE '%'||$1||'%' ORDER BY id DESC LIMIT 50", r.URL.Query().Get("q"))
	}, "reception", "clinician"))
	m.HandleFunc("POST /api/visits", auth(func(w http.ResponseWriter, r *http.Request) {
		if b, ok := read(w, r); ok {
			exec(w, "INSERT INTO visits(patient_id) VALUES($1)", b.PatientID)
		}
	}, "reception"))
	m.HandleFunc("GET /api/visits", auth(func(w http.ResponseWriter, r *http.Request) {
		// Clinical columns are filled only for clinical staff.
		list(w, `SELECT v.id,p.name,v.status,(v.created AT TIME ZONE 'Africa/Nairobi')::date AS date,
			CASE WHEN $2 IN ('clinician','admin') THEN v.temp_c END AS temp_c, CASE WHEN $2 IN ('clinician','admin') THEN v.bp END AS bp,
			CASE WHEN $2 IN ('clinician','admin') THEN v.weight_kg END AS weight_kg, CASE WHEN $2 IN ('clinician','admin') THEN v.diagnosis END AS diagnosis,
			coalesce((SELECT sum(cents) FROM charges c WHERE c.visit_id=v.id),0)-coalesce((SELECT sum(cents) FROM payments y WHERE y.visit_id=v.id),0) AS due_cents
			FROM visits v JOIN patients p ON p.id=v.patient_id
			WHERE p.name ILIKE '%'||$1||'%' OR p.phone ILIKE '%'||$1||'%' ORDER BY v.id DESC LIMIT 200`, r.URL.Query().Get("q"), r.Header.Get("X-Role"))
	}, "reception", "clinician", "cashier"))
	m.HandleFunc("PUT /api/visits/{id}/triage", auth(func(w http.ResponseWriter, r *http.Request) {
		if b, ok := read(w, r); ok {
			exec(w, "UPDATE visits SET temp_c=$1,bp=$2,weight_kg=$3,status='triaged' WHERE id=$4 AND status='waiting'", b.Temp, b.BP, b.Weight, r.PathValue("id"))
		}
	}, "clinician"))
	m.HandleFunc("PUT /api/visits/{id}/consult", auth(consult, "clinician"))
	modules(m)
	accounts(m)
	mfa(m)
	wards(m)
	claims(m)
	patients(m)
	extras(m)
	m.HandleFunc("GET /api/patients/{id}/history", auth(func(w http.ResponseWriter, r *http.Request) {
		list(w, `SELECT v.id AS visit_id,(v.created AT TIME ZONE 'Africa/Nairobi')::date AS date,v.temp_c,v.bp,v.weight_kg,v.diagnosis,v.notes,
			(SELECT string_agg(t.name||': '||coalesce(o.result,'pending'),'; ') FROM lab_orders o JOIN lab_tests t ON t.id=o.test_id WHERE o.visit_id=v.id) AS lab,
			(SELECT string_agg(d.name||' x'||p.qty,'; ') FROM prescriptions p JOIN drugs d ON d.id=p.drug_id WHERE p.visit_id=v.id) AS prescriptions,
			(SELECT summary FROM admissions a WHERE a.visit_id=v.id) AS discharge_summary
			FROM visits v WHERE v.patient_id=$1 ORDER BY v.id DESC`, r.PathValue("id"))
	}, "clinician"))
	log.Fatal(http.ListenAndServe(":8080", m))
}
