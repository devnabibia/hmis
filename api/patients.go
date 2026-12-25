package main

import (
	"encoding/json"
	"net/http"
	"strings"
)

type change struct {
	Name, Phone, Sex, Dob, Password, Purpose, Given string
	NewPassword                                    string `json:"new_password"`
	PatientID                                      int    `json:"patient_id"`
}

func with(f func(http.ResponseWriter, *http.Request, change)) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		var c change
		if err := json.NewDecoder(r.Body).Decode(&c); err != nil {
			fail(w, err)
			return
		}
		f(w, r, c)
	}
}

func patients(m *http.ServeMux) {
	// Blank fields are left as they are. The old record is kept in the same statement.
	m.HandleFunc("PUT /api/patients/{id}", auth(with(func(w http.ResponseWriter, r *http.Request, c change) {
		exec(w, `WITH old AS (INSERT INTO patient_changes(patient_id,previous) SELECT id,to_jsonb(p) FROM patients p WHERE id=$5)
			UPDATE patients SET name=coalesce(NULLIF(trim($1),''),name), phone=coalesce(NULLIF($2,''),phone),
			sex=coalesce(NULLIF($3,''),sex), dob=coalesce(NULLIF($4,'')::date,dob) WHERE id=$5`, c.Name, c.Phone, c.Sex, c.Dob, r.PathValue("id"))
	}), "reception"))
	m.HandleFunc("POST /api/consents", auth(with(func(w http.ResponseWriter, _ *http.Request, c change) {
		given := strings.ToLower(strings.TrimSpace(c.Given))
		if given != "yes" && given != "no" {
			http.Error(w, "given must be yes or no", 400)
			return
		}
		exec(w, "INSERT INTO consents(patient_id,purpose,given) VALUES($1,$2,$3)", c.PatientID, strings.TrimSpace(c.Purpose), given == "yes")
	}), "reception", "clinician"))
	m.HandleFunc("GET /api/consents", auth(get("SELECT DISTINCT ON (patient_id,purpose) patient_id,purpose,given,recorded FROM consents ORDER BY patient_id,purpose,id DESC"), "reception", "clinician"))
	// Changing or resetting a password signs that account out everywhere.
	m.HandleFunc("POST /api/password", auth(with(func(w http.ResponseWriter, r *http.Request, c change) {
		if len(c.NewPassword) < 10 {
			http.Error(w, "new password needs 10+ characters", 400)
			return
		}
		exec(w, `WITH u AS (UPDATE users SET pass_hash=crypt($1,gen_salt('bf',12)) WHERE pass_hash=crypt($2,pass_hash)
			AND id=(SELECT user_id FROM sessions WHERE token_hash=encode(digest($3,'sha256'),'hex')) RETURNING id)
			DELETE FROM sessions WHERE user_id IN (SELECT id FROM u)`, c.NewPassword, c.Password, strings.TrimPrefix(r.Header.Get("Authorization"), "Bearer "))
	}), "reception", "clinician", "lab", "pharmacist", "cashier"))
	m.HandleFunc("POST /api/users/{id}/password", auth(with(func(w http.ResponseWriter, r *http.Request, c change) {
		if len(c.NewPassword) < 10 {
			http.Error(w, "new password needs 10+ characters", 400)
			return
		}
		// Count the user row, not the sessions, so a signed-out user can be reset.
		exec(w, `WITH gone AS (DELETE FROM sessions WHERE user_id=$2)
			UPDATE users SET pass_hash=crypt($1,gen_salt('bf',12)),failed=0,locked_until=NULL WHERE id=$2`, c.NewPassword, r.PathValue("id"))
	})))
}
