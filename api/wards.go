package main

import (
	"encoding/json"
	"net/http"
	"strings"
)

func wards(m *http.ServeMux) {
	m.HandleFunc("GET /api/beds", auth(get(`SELECT b.id,b.ward,b.label,a.id AS admission_id,p.name AS patient FROM beds b
		LEFT JOIN admissions a ON a.bed_id=b.id AND a.discharged IS NULL
		LEFT JOIN visits v ON v.id=a.visit_id LEFT JOIN patients p ON p.id=v.patient_id ORDER BY b.ward,b.id`), "clinician"))
	m.HandleFunc("POST /api/admissions", auth(func(w http.ResponseWriter, r *http.Request) {
		var in struct {
			VisitID int `json:"visit_id"`
			BedID   int `json:"bed_id"`
		}
		if err := json.NewDecoder(r.Body).Decode(&in); err != nil {
			fail(w, err)
			return
		}
		exec(w, "INSERT INTO admissions(visit_id,bed_id) SELECT id,$2 FROM visits WHERE id=$1 AND status='consulted'", in.VisitID, in.BedID)
	}, "clinician"))
	// Discharge and the bed charge happen in one statement. Days are nights stayed, at least one.
	m.HandleFunc("POST /api/admissions/{id}/discharge", auth(func(w http.ResponseWriter, r *http.Request) {
		var in struct{ Summary string }
		if err := json.NewDecoder(r.Body).Decode(&in); err != nil || strings.TrimSpace(in.Summary) == "" {
			http.Error(w, "a discharge summary is required", 400)
			return
		}
		exec(w, `WITH d AS (UPDATE admissions SET discharged=now(),summary=$1 WHERE id=$2 AND discharged IS NULL RETURNING visit_id,bed_id,coalesce(segment_start,admitted) AS since,discharged,billed_days),
			n AS (SELECT visit_id,bed_id,greatest(CASE WHEN billed_days=0 THEN 1 ELSE 0 END,(discharged AT TIME ZONE 'Africa/Nairobi')::date-(since AT TIME ZONE 'Africa/Nairobi')::date) AS days FROM d)
			INSERT INTO charges(visit_id,item,cents) SELECT n.visit_id,b.ward||' ward bed x'||n.days,b.daily_cents*n.days FROM n JOIN beds b ON b.id=n.bed_id`, in.Summary, r.PathValue("id"))
	}, "clinician"))
}
