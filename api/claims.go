package main

import (
	"encoding/json"
	"net/http"
	"strings"
)

type claimIn struct {
	VisitID int    `json:"visit_id"`
	PayerID int    `json:"payer_id"`
	Member  string `json:"member_no"`
	ICD11   string `json:"icd11"`
	Cents   *int64 `json:"cents"`
	Note    string `json:"note"`
}

const due = "coalesce((SELECT sum(cents) FROM charges WHERE visit_id=c.visit_id),0)-coalesce((SELECT sum(cents) FROM payments WHERE visit_id=c.visit_id),0)"

// These record claims. Nothing is sent to any insurer.
func claims(m *http.ServeMux) {
	m.HandleFunc("GET /api/payers", auth(get("SELECT * FROM payers ORDER BY id"), "cashier"))
	m.HandleFunc("GET /api/claims", auth(get("SELECT c.id,c.visit_id,pt.name AS patient,p.name AS payer,c.member_no,c.icd11,v.diagnosis,c.status,c.claimed_cents,c.paid_cents,c.note FROM claims c JOIN payers p ON p.id=c.payer_id JOIN visits v ON v.id=c.visit_id JOIN patients pt ON pt.id=v.patient_id ORDER BY c.id DESC LIMIT 100"), "cashier"))
	m.HandleFunc("POST /api/claims", auth(func(w http.ResponseWriter, r *http.Request) {
		var in claimIn
		if err := json.NewDecoder(r.Body).Decode(&in); err != nil {
			fail(w, err)
			return
		}
		exec(w, `INSERT INTO claims(visit_id,payer_id,member_no,icd11) SELECT v.id,p.id,$3,$4 FROM visits v, payers p
			WHERE v.id=$1 AND p.id=$2 AND v.status='consulted' AND (p.kind<>'sha' OR $4<>'')`, in.VisitID, in.PayerID, strings.TrimSpace(in.Member), strings.TrimSpace(in.ICD11))
	}, "cashier"))
	// The amount is fixed at submission, after any inpatient stay has ended.
	m.HandleFunc("POST /api/claims/{id}/submit", auth(func(w http.ResponseWriter, r *http.Request) {
		exec(w, "UPDATE claims c SET status='submitted',claimed_cents="+due+` WHERE c.id=$1 AND c.status IN ('draft','rejected') AND `+due+`>0
			AND NOT EXISTS(SELECT 1 FROM admissions a WHERE a.visit_id=c.visit_id AND a.discharged IS NULL)`, r.PathValue("id"))
	}, "cashier"))
	// cents=0 records a rejection. A payment also goes on the patient's bill.
	m.HandleFunc("POST /api/claims/{id}/settle", auth(settle, "cashier"))
}

func settle(w http.ResponseWriter, r *http.Request) {
	var in claimIn
	if err := json.NewDecoder(r.Body).Decode(&in); err != nil || in.Cents == nil || *in.Cents < 0 {
		http.Error(w, "enter the amount paid in cents, or 0 if rejected", 400)
		return
	}
	tx, err := db.Begin()
	if err != nil {
		fail(w, err)
		return
	}
	defer tx.Rollback()
	var visit int
	var owed, claimed int64
	// Locking the visit stops a cashier payment landing at the same moment.
	err = tx.QueryRow("SELECT v.id FROM visits v JOIN claims c ON c.visit_id=v.id WHERE c.id=$1 FOR UPDATE OF v", r.PathValue("id")).Scan(&visit)
	if err == nil {
		err = tx.QueryRow("SELECT "+due+",c.claimed_cents FROM claims c WHERE c.id=$1 AND c.status='submitted' FOR UPDATE", r.PathValue("id")).Scan(&owed, &claimed)
	}
	if err != nil || *in.Cents > owed || *in.Cents > claimed {
		http.Error(w, "claim is not submitted, or the amount exceeds what is owed", 409)
		return
	}
	status := "paid"
	if *in.Cents == 0 {
		status = "rejected"
	}
	_, err = tx.Exec("UPDATE claims SET status=$1,paid_cents=$2,note=$3 WHERE id=$4", status, *in.Cents, in.Note, r.PathValue("id"))
	if err == nil && *in.Cents > 0 {
		_, err = tx.Exec("INSERT INTO payments(visit_id,cents,method) VALUES($1,$2,'insurance')", visit, *in.Cents)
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
