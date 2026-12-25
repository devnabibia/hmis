package main

import (
	"encoding/json"
	"net/http"
	"strings"
)

type extra struct {
	VisitID     int    `json:"visit_id"`
	DrugID      int    `json:"drug_id"`
	TestID      int    `json:"test_id"`
	BedID       int    `json:"bed_id"`
	AdmissionID int    `json:"admission_id"`
	Qty         int    `json:"qty"`
	Cents       int64  `json:"cents"`
	Name        string `json:"name"`
	Ward        string `json:"ward"`
	Label       string `json:"label"`
	Note        string `json:"note"`
	Reason      string `json:"reason"`
	Instr       string `json:"instructions"`
}

func on(m *http.ServeMux, pattern string, f func(http.ResponseWriter, *http.Request, extra), roles ...string) {
	m.HandleFunc(pattern, auth(func(w http.ResponseWriter, r *http.Request) {
		var x extra
		if err := json.NewDecoder(r.Body).Decode(&x); err != nil {
			fail(w, err)
			return
		}
		if x.Cents < 0 {
			http.Error(w, "amount cannot be negative", 400)
			return
		}
		x.Name, x.Note, x.Reason = strings.TrimSpace(x.Name), strings.TrimSpace(x.Note), strings.TrimSpace(x.Reason)
		f(w, r, x)
	}, roles...))
}

// Whole nights in the current bed, East Africa Time.
const nights = "((now() AT TIME ZONE 'Africa/Nairobi')::date-(coalesce(a.segment_start,a.admitted) AT TIME ZONE 'Africa/Nairobi')::date)"

func extras(m *http.ServeMux) {
	on(m, "POST /api/prescriptions", func(w http.ResponseWriter, _ *http.Request, x extra) {
		exec(w, "INSERT INTO prescriptions(visit_id,drug_id,qty,instructions) SELECT id,$2,$3,$4 FROM visits WHERE id=$1 AND status='consulted'", x.VisitID, x.DrugID, x.Qty, x.Instr)
	}, "clinician")
	on(m, "POST /api/notes", func(w http.ResponseWriter, r *http.Request, x extra) {
		exec(w, `INSERT INTO nursing_notes(admission_id,note,author) SELECT a.id,$2,u.username FROM admissions a, sessions s JOIN users u ON u.id=s.user_id
			WHERE a.id=$1 AND a.discharged IS NULL AND $2<>'' AND s.token_hash=encode(digest($3,'sha256'),'hex')`, x.AdmissionID, x.Note, strings.TrimPrefix(r.Header.Get("Authorization"), "Bearer "))
	}, "clinician")
	m.HandleFunc("GET /api/notes", auth(get("SELECT n.created,p.name,n.note,n.author FROM nursing_notes n JOIN admissions a ON a.id=n.admission_id JOIN visits v ON v.id=a.visit_id JOIN patients p ON p.id=v.patient_id WHERE a.discharged IS NULL ORDER BY n.id DESC LIMIT 200"), "clinician"))
	// Nights in the old bed are billed at its rate before the move.
	on(m, "POST /api/transfers", func(w http.ResponseWriter, _ *http.Request, x extra) {
		exec(w, `WITH old AS (SELECT a.id,a.visit_id,a.bed_id,`+nights+` AS n FROM admissions a WHERE a.id=$1 AND a.discharged IS NULL AND a.bed_id<>$2 FOR UPDATE),
			moved AS (UPDATE admissions a SET bed_id=$2,segment_start=now(),billed_days=a.billed_days+old.n FROM old WHERE a.id=old.id)
			INSERT INTO charges(visit_id,item,cents) SELECT old.visit_id,b.ward||' ward bed x'||old.n,b.daily_cents*old.n FROM old JOIN beds b ON b.id=old.bed_id`, x.AdmissionID, x.BedID)
	}, "clinician")

	// Setup. No roles listed means admin only.
	on(m, "POST /api/setup/drugs", func(w http.ResponseWriter, _ *http.Request, x extra) {
		exec(w, "INSERT INTO drugs(name,price_cents,stock) SELECT $1,$2,0 WHERE $1<>''", x.Name, x.Cents)
	})
	on(m, "POST /api/setup/tests", func(w http.ResponseWriter, _ *http.Request, x extra) {
		exec(w, "INSERT INTO lab_tests(name,price_cents) SELECT $1,$2 WHERE $1<>''", x.Name, x.Cents)
	})
	on(m, "POST /api/setup/beds", func(w http.ResponseWriter, _ *http.Request, x extra) {
		exec(w, "INSERT INTO beds(ward,label,daily_cents) SELECT $1,$2,$3 WHERE $1<>'' AND $2<>''", x.Ward, x.Label, x.Cents)
	})
	on(m, "POST /api/setup/insurers", func(w http.ResponseWriter, _ *http.Request, x extra) {
		exec(w, "INSERT INTO payers(name,kind) SELECT $1,'private' WHERE $1<>''", x.Name)
	})
	on(m, "POST /api/setup/fee", func(w http.ResponseWriter, _ *http.Request, x extra) {
		exec(w, "UPDATE settings SET cents=$1 WHERE key='consultation_fee'", x.Cents)
	})
	on(m, "POST /api/setup/drug-price", func(w http.ResponseWriter, _ *http.Request, x extra) {
		exec(w, "UPDATE drugs SET price_cents=$1 WHERE id=$2", x.Cents, x.DrugID)
	})
	on(m, "POST /api/setup/test-price", func(w http.ResponseWriter, _ *http.Request, x extra) {
		exec(w, "UPDATE lab_tests SET price_cents=$1 WHERE id=$2", x.Cents, x.TestID)
	})
	on(m, "POST /api/setup/bed-price", func(w http.ResponseWriter, _ *http.Request, x extra) {
		exec(w, "UPDATE beds SET daily_cents=$1 WHERE id=$2", x.Cents, x.BedID)
	})
	// A credit is a new negative line with a reason, so the original charge stays visible.
	on(m, "POST /api/credits", credit)

	m.HandleFunc("GET /api/report/range", auth(func(w http.ResponseWriter, r *http.Request) {
		list(w, `WITH d AS (SELECT $1::date AS a, $2::date AS b)
			SELECT 'Visits' AS measure, count(*)::text AS value FROM visits,d WHERE (created AT TIME ZONE 'Africa/Nairobi')::date BETWEEN a AND b
			UNION ALL SELECT 'Charged (KSh)', (coalesce(sum(cents),0)/100.0)::numeric(14,2)::text FROM charges,d WHERE (created AT TIME ZONE 'Africa/Nairobi')::date BETWEEN a AND b
			UNION ALL SELECT 'Collected by '||method||' (KSh)', (sum(cents)/100.0)::numeric(14,2)::text FROM payments,d WHERE (created AT TIME ZONE 'Africa/Nairobi')::date BETWEEN a AND b GROUP BY method`,
			r.URL.Query().Get("from"), r.URL.Query().Get("to"))
	}))
	m.HandleFunc("GET /api/patients/{id}/export", auth(func(w http.ResponseWriter, r *http.Request) {
		var out []byte
		err := db.QueryRow(`SELECT json_build_object('patient',to_jsonb(p),
			'visits',(SELECT json_agg(to_jsonb(v) || jsonb_build_object(
				'lab',(SELECT json_agg(to_jsonb(o)||jsonb_build_object('test',t.name)) FROM lab_orders o JOIN lab_tests t ON t.id=o.test_id WHERE o.visit_id=v.id),
				'prescriptions',(SELECT json_agg(to_jsonb(x)||jsonb_build_object('drug',d.name)) FROM prescriptions x JOIN drugs d ON d.id=x.drug_id WHERE x.visit_id=v.id),
				'admission',(SELECT to_jsonb(a) FROM admissions a WHERE a.visit_id=v.id),
				'nursing_notes',(SELECT json_agg(n) FROM nursing_notes n JOIN admissions a ON a.id=n.admission_id WHERE a.visit_id=v.id),
				'charges',(SELECT json_agg(c) FROM charges c WHERE c.visit_id=v.id),
				'payments',(SELECT json_agg(y) FROM payments y WHERE y.visit_id=v.id),
				'claims',(SELECT json_agg(k) FROM claims k WHERE k.visit_id=v.id))) FROM visits v WHERE v.patient_id=p.id),
			'consents',(SELECT json_agg(c) FROM consents c WHERE c.patient_id=p.id),
			'appointments',(SELECT json_agg(a) FROM appointments a WHERE a.patient_id=p.id),
			'previous_details',(SELECT json_agg(h) FROM patient_changes h WHERE h.patient_id=p.id)) FROM patients p WHERE p.id=$1`, r.PathValue("id")).Scan(&out)
		if err != nil {
			fail(w, err)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		w.Write(out)
	}))
}

func credit(w http.ResponseWriter, _ *http.Request, x extra) {
	tx, err := db.Begin()
	if err != nil {
		fail(w, err)
		return
	}
	defer tx.Rollback()
	var owed int64
	_, err = tx.Exec("SELECT id FROM visits WHERE id=$1 FOR UPDATE", x.VisitID)
	if err == nil {
		err = tx.QueryRow("SELECT coalesce((SELECT sum(cents) FROM charges WHERE visit_id=$1),0)-coalesce((SELECT sum(cents) FROM payments WHERE visit_id=$1),0)", x.VisitID).Scan(&owed)
	}
	if err != nil || x.Reason == "" || x.Cents <= 0 || x.Cents > owed {
		http.Error(w, "give a reason and an amount no larger than what is owed", 409)
		return
	}
	if _, err = tx.Exec("INSERT INTO charges(visit_id,item,cents) VALUES($1,'Credit: '||$2,$3)", x.VisitID, x.Reason, -x.Cents); err == nil {
		err = tx.Commit()
	}
	if err != nil {
		fail(w, err)
		return
	}
	w.Write([]byte(`{"ok":true}`))
}
