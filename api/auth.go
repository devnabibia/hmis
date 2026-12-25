package main

import (
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"log"
	"net/http"
	"slices"
	"strings"
)

type recorder struct {
	http.ResponseWriter
	code int
}

func (r *recorder) WriteHeader(c int) { r.code = c; r.ResponseWriter.WriteHeader(c) }

func record(user, method, path string, code int) {
	if _, err := db.Exec("INSERT INTO audit(username,method,path,status) VALUES($1,$2,$3,$4)", user, method, path, code); err != nil {
		log.Print("audit failed: ", err)
	}
}

func auth(h http.HandlerFunc, roles ...string) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		token := strings.TrimPrefix(r.Header.Get("Authorization"), "Bearer ")
		var user, role string
		err := db.QueryRow("SELECT u.username,u.role FROM sessions s JOIN users u ON u.id=s.user_id WHERE s.token_hash=encode(digest($1,'sha256'),'hex') AND s.expires>now() AND u.active", token).Scan(&user, &role)
		rec := &recorder{w, 200}
		if err != nil || (role != "admin" && !slices.Contains(roles, role)) {
			http.Error(rec, "sign in with an account that can do this", http.StatusForbidden)
		} else {
			r.Body = http.MaxBytesReader(w, r.Body, 1<<20)
			r.Header.Set("X-Role", role)
			h(rec, r)
		}
		record(user, r.Method, r.URL.Path, rec.code) // views are logged too
	}
}

type creds struct{ Username, Password, Role string }

// Five wrong passwords lock the account for 15 minutes.
func login(w http.ResponseWriter, r *http.Request) {
	var c creds
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 4096)).Decode(&c); err != nil {
		fail(w, err)
		return
	}
	var id int
	var ok bool
	var role string
	err := db.QueryRow(`UPDATE users SET
		failed = CASE WHEN pass_hash=crypt($2,pass_hash) OR failed>=4 THEN 0 ELSE failed+1 END,
		locked_until = CASE WHEN pass_hash<>crypt($2,pass_hash) AND failed>=4 THEN now()+interval '15 minutes' END
		WHERE username=$1 AND active AND (locked_until IS NULL OR locked_until<now())
		RETURNING id, role, pass_hash=crypt($2,pass_hash)`, c.Username, c.Password).Scan(&id, &role, &ok)
	if err != nil || !ok {
		record(c.Username, "POST", "/api/login", 401)
		http.Error(w, "wrong username or password, or account locked", 401)
		return
	}
	b := make([]byte, 32)
	if _, err = rand.Read(b); err != nil {
		fail(w, err)
		return
	}
	token := hex.EncodeToString(b)
	if _, err = db.Exec("INSERT INTO sessions VALUES(encode(digest($1,'sha256'),'hex'),$2,now()+interval '8 hours')", token, id); err != nil {
		fail(w, err)
		return
	}
	record(c.Username, "POST", "/api/login", 200)
	json.NewEncoder(w).Encode(map[string]string{"token": token, "role": role})
}

func accounts(m *http.ServeMux) {
	m.HandleFunc("POST /api/login", login)
	m.HandleFunc("POST /api/logout", auth(func(w http.ResponseWriter, r *http.Request) {
		exec(w, "DELETE FROM sessions WHERE token_hash=encode(digest($1,'sha256'),'hex')", strings.TrimPrefix(r.Header.Get("Authorization"), "Bearer "))
	}, "reception", "clinician", "lab", "pharmacist", "cashier"))
	m.HandleFunc("GET /api/users", auth(get("SELECT id,username,role,active FROM users ORDER BY id")))
	m.HandleFunc("POST /api/users", auth(func(w http.ResponseWriter, r *http.Request) {
		var c creds
		if err := json.NewDecoder(r.Body).Decode(&c); err != nil || c.Username == "" || len(c.Password) < 10 {
			http.Error(w, "username and a password of 10+ characters are required", 400)
			return
		}
		exec(w, "INSERT INTO users(username,pass_hash,role) VALUES($1,crypt($2,gen_salt('bf',12)),$3)", c.Username, c.Password, c.Role)
	}))
	m.HandleFunc("POST /api/users/{id}/disable", auth(func(w http.ResponseWriter, r *http.Request) {
		exec(w, "UPDATE users SET active=false WHERE id=$1 AND role<>'admin'", r.PathValue("id"))
	}))
	m.HandleFunc("GET /api/audit", auth(get("SELECT at,username,method,path,status FROM audit ORDER BY id DESC LIMIT 200")))
}
