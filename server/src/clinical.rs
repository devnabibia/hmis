//! Patients, visits, lab, appointments, wards and consent.
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Extension, Router};
use sqlx::PgPool;
use std::collections::HashMap;

use crate::auth::{guard, User, ADMIN};
use crate::http::{exec, json_text, list, ok, Body, Fail, Reply};

type Db = State<PgPool>;
type Id = Path<String>;
type Params = Query<HashMap<String, String>>;

const VISITS: &str = r#"SELECT v.id,p.name,v.status,(v.created AT TIME ZONE 'Africa/Nairobi')::date AS date,
			CASE WHEN $2 IN ('clinician','admin') THEN v.temp_c END AS temp_c, CASE WHEN $2 IN ('clinician','admin') THEN v.bp END AS bp,
			CASE WHEN $2 IN ('clinician','admin') THEN v.weight_kg END AS weight_kg, CASE WHEN $2 IN ('clinician','admin') THEN v.diagnosis END AS diagnosis,
			coalesce((SELECT sum(cents) FROM charges c WHERE c.visit_id=v.id),0)-coalesce((SELECT sum(cents) FROM payments y WHERE y.visit_id=v.id),0) AS due_cents
			FROM visits v JOIN patients p ON p.id=v.patient_id
			WHERE p.name ILIKE '%'||$1||'%' OR p.phone ILIKE '%'||$1||'%' ORDER BY v.id DESC LIMIT 200"#;
const HISTORY: &str = r#"SELECT v.id AS visit_id,(v.created AT TIME ZONE 'Africa/Nairobi')::date AS date,v.temp_c,v.bp,v.weight_kg,v.diagnosis,v.notes,
			(SELECT string_agg(t.name||': '||coalesce(o.result,'pending'),'; ') FROM lab_orders o JOIN lab_tests t ON t.id=o.test_id WHERE o.visit_id=v.id) AS lab,
			(SELECT string_agg(d.name||' x'||p.qty,'; ') FROM prescriptions p JOIN drugs d ON d.id=p.drug_id WHERE p.visit_id=v.id) AS prescriptions,
			(SELECT summary FROM admissions a WHERE a.visit_id=v.id) AS discharge_summary
			FROM visits v WHERE v.patient_id=$1::int ORDER BY v.id DESC"#;
const LABTESTS: &str = r#"SELECT * FROM lab_tests ORDER BY name"#;
const LAB: &str = r#"SELECT o.id,o.visit_id,pt.name AS patient,t.name,o.result FROM lab_orders o JOIN lab_tests t ON t.id=o.test_id JOIN visits v ON v.id=o.visit_id JOIN patients pt ON pt.id=v.patient_id ORDER BY o.result IS NOT NULL, o.id DESC LIMIT 100"#;
const LABORDER: &str = r#"WITH o AS (INSERT INTO lab_orders(visit_id,test_id) VALUES($1,$2) RETURNING visit_id,test_id)
			INSERT INTO charges(visit_id,item,cents) SELECT o.visit_id,t.name,t.price_cents FROM o JOIN lab_tests t ON t.id=o.test_id"#;
const APPTS: &str = r#"SELECT a.id,p.name,p.phone,a.at,a.reason FROM appointments a JOIN patients p ON p.id=a.patient_id WHERE a.at >= (now() AT TIME ZONE 'Africa/Nairobi')::date ORDER BY a.at LIMIT 100"#;
const BEDS: &str = r#"SELECT b.id,b.ward,b.label,a.id AS admission_id,p.name AS patient FROM beds b
		LEFT JOIN admissions a ON a.bed_id=b.id AND a.discharged IS NULL
		LEFT JOIN visits v ON v.id=a.visit_id LEFT JOIN patients p ON p.id=v.patient_id ORDER BY b.ward,b.id"#;
const DISCHARGE: &str = r#"WITH d AS (UPDATE admissions SET discharged=now(),summary=$1 WHERE id=$2::int AND discharged IS NULL RETURNING visit_id,bed_id,coalesce(segment_start,admitted) AS since,discharged,billed_days),
			n AS (SELECT visit_id,bed_id,greatest(CASE WHEN billed_days=0 THEN 1 ELSE 0 END,(discharged AT TIME ZONE 'Africa/Nairobi')::date-(since AT TIME ZONE 'Africa/Nairobi')::date) AS days FROM d)
			INSERT INTO charges(visit_id,item,cents) SELECT n.visit_id,b.ward||' ward bed x'||n.days,b.daily_cents*n.days FROM n JOIN beds b ON b.id=n.bed_id"#;
const EDIT: &str = r#"WITH old AS (INSERT INTO patient_changes(patient_id,previous) SELECT id,to_jsonb(p) FROM patients p WHERE id=$5::int)
			UPDATE patients SET name=coalesce(NULLIF(trim($1),''),name), phone=coalesce(NULLIF($2,''),phone),
			sex=coalesce(NULLIF($3,''),sex), dob=coalesce(NULLIF($4,'')::date,dob) WHERE id=$5::int"#;
const CONSENTS: &str = r#"SELECT DISTINCT ON (patient_id,purpose) patient_id,purpose,given,recorded FROM consents ORDER BY patient_id,purpose,id DESC"#;
const NOTES: &str = r#"SELECT n.created,p.name,n.note,n.author FROM nursing_notes n JOIN admissions a ON a.id=n.admission_id JOIN visits v ON v.id=a.visit_id JOIN patients p ON p.id=v.patient_id WHERE a.discharged IS NULL ORDER BY n.id DESC LIMIT 200"#;
const NEWNOTE: &str = r#"INSERT INTO nursing_notes(admission_id,note,author) SELECT a.id,$2,u.username FROM admissions a, sessions s JOIN users u ON u.id=s.user_id
			WHERE a.id=$1 AND a.discharged IS NULL AND $2<>'' AND s.token_hash=encode(digest($3,'sha256'),'hex')"#;
const EXPORT: &str = r#"SELECT (json_build_object('patient',to_jsonb(p),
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
			'previous_details',(SELECT json_agg(h) FROM patient_changes h WHERE h.patient_id=p.id)))::text FROM patients p WHERE p.id=$1::int"#;

// Whole nights in the current bed, East Africa Time.
const NIGHTS: &str = r#"((now() AT TIME ZONE 'Africa/Nairobi')::date-(coalesce(a.segment_start,a.admitted) AT TIME ZONE 'Africa/Nairobi')::date)"#;

fn bad(msg: &'static str) -> Fail {
    Fail(StatusCode::BAD_REQUEST, msg)
}

async fn add_patient(State(db): Db, Body(b): Body) -> Reply {
    if b.name.trim().is_empty() {
        return Err(bad("name is required"));
    }
    exec(&db, sqlx::query("INSERT INTO patients(name,phone,sex,dob) VALUES($1,$2,$3,NULLIF($4,'')::date)")
        .bind(b.name).bind(b.phone).bind(b.sex).bind(b.dob)).await
}

async fn patients(State(db): Db, Query(p): Params) -> Reply {
    let q = p.get("q").map(String::as_str).unwrap_or_default();
    list(&db, "SELECT * FROM patients WHERE name ILIKE '%'||$1||'%' OR phone ILIKE '%'||$1||'%' ORDER BY id DESC LIMIT 50", &[q]).await
}

// Blank fields are left as they are. The old record is kept in the same statement.
async fn edit_patient(State(db): Db, Path(id): Id, Body(c): Body) -> Reply {
    exec(&db, sqlx::query(EDIT).bind(c.name).bind(c.phone).bind(c.sex).bind(c.dob).bind(id)).await
}

async fn start_visit(State(db): Db, Body(b): Body) -> Reply {
    exec(&db, sqlx::query("INSERT INTO visits(patient_id) VALUES($1)").bind(b.patient_id)).await
}

// Clinical columns are filled only for clinical staff.
async fn visits(State(db): Db, Extension(u): Extension<User>, Query(p): Params) -> Reply {
    let q = p.get("q").map(String::as_str).unwrap_or_default();
    list(&db, VISITS, &[q, &u.role]).await
}

async fn triage(State(db): Db, Path(id): Id, Body(b): Body) -> Reply {
    exec(&db, sqlx::query("UPDATE visits SET temp_c=$1,bp=$2,weight_kg=$3,status='triaged' WHERE id=$4::int AND status='waiting'")
        .bind(b.temp_c).bind(b.bp).bind(b.weight_kg).bind(id)).await
}

async fn consult(State(db): Db, Path(id): Id, Body(b): Body) -> Reply {
    let mut tx = db.begin().await?;
    let done = sqlx::query("UPDATE visits SET notes=$1,diagnosis=$2,status='consulted' WHERE id=$3::int AND status IN ('waiting','triaged')")
        .bind(b.notes).bind(b.diagnosis).bind(&id).execute(&mut *tx).await?;
    if done.rows_affected() == 0 {
        return Err(Fail(StatusCode::CONFLICT, "visit not found or already consulted"));
    }
    sqlx::query("INSERT INTO charges(visit_id,item,cents) SELECT $1::int,'Consultation',cents FROM settings WHERE key='consultation_fee'")
        .bind(&id).execute(&mut *tx).await?;
    if b.drug_id > 0 {
        sqlx::query("INSERT INTO prescriptions(visit_id,drug_id,qty,instructions) VALUES($1::int,$2,$3,$4)")
            .bind(&id).bind(b.drug_id).bind(b.qty).bind(b.instructions).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    ok()
}

async fn history(State(db): Db, Path(id): Id) -> Reply {
    list(&db, HISTORY, &[&id]).await
}

async fn export(State(db): Db, Path(id): Id) -> Reply {
    let record: String = sqlx::query_scalar(EXPORT).bind(id).fetch_one(&db).await?;
    Ok(json_text(record))
}

async fn prescribe(State(db): Db, Body(x): Body) -> Reply {
    exec(&db, sqlx::query("INSERT INTO prescriptions(visit_id,drug_id,qty,instructions) SELECT id,$2,$3,$4 FROM visits WHERE id=$1 AND status='consulted'")
        .bind(x.visit_id).bind(x.drug_id).bind(x.qty).bind(x.instructions)).await
}

async fn lab_tests(State(db): Db) -> Reply {
    list(&db, LABTESTS, &[]).await
}

async fn lab_orders(State(db): Db) -> Reply {
    list(&db, LAB, &[]).await
}

// The order and its charge are one statement, so neither exists without the other.
async fn order_test(State(db): Db, Body(b): Body) -> Reply {
    exec(&db, sqlx::query(LABORDER).bind(b.visit_id).bind(b.test_id)).await
}

async fn lab_result(State(db): Db, Path(id): Id, Body(b): Body) -> Reply {
    if b.result.trim().is_empty() {
        return Err(bad("result is required"));
    }
    exec(&db, sqlx::query("UPDATE lab_orders SET result=$1 WHERE id=$2::int AND result IS NULL").bind(b.result).bind(id)).await
}

async fn appointments(State(db): Db) -> Reply {
    list(&db, APPTS, &[]).await
}

async fn book(State(db): Db, Body(b): Body) -> Reply {
    exec(&db, sqlx::query("INSERT INTO appointments(patient_id,at,reason) VALUES($1,$2::text::timestamp,$3)")
        .bind(b.patient_id).bind(b.at).bind(b.reason)).await
}

async fn beds(State(db): Db) -> Reply {
    list(&db, BEDS, &[]).await
}

async fn admit(State(db): Db, Body(b): Body) -> Reply {
    exec(&db, sqlx::query("INSERT INTO admissions(visit_id,bed_id) SELECT id,$2 FROM visits WHERE id=$1 AND status='consulted'")
        .bind(b.visit_id).bind(b.bed_id)).await
}

// Discharge and the bed charge happen in one statement. Days are nights stayed, at least one.
async fn discharge(State(db): Db, Path(id): Id, Body(b): Body) -> Reply {
    if b.summary.trim().is_empty() {
        return Err(bad("a discharge summary is required"));
    }
    exec(&db, sqlx::query(DISCHARGE).bind(b.summary).bind(id)).await
}

async fn notes(State(db): Db) -> Reply {
    list(&db, NOTES, &[]).await
}

async fn add_note(State(db): Db, Extension(u): Extension<User>, Body(x): Body) -> Reply {
    exec(&db, sqlx::query(NEWNOTE).bind(x.admission_id).bind(x.note.trim().to_string()).bind(u.token)).await
}

// Nights in the old bed are billed at its rate before the move.
async fn transfer(State(db): Db, Body(x): Body) -> Reply {
    let sql = format!(
        "WITH old AS (SELECT a.id,a.visit_id,a.bed_id,{NIGHTS} AS n FROM admissions a WHERE a.id=$1 AND a.discharged IS NULL AND a.bed_id<>$2 FOR UPDATE), \
         moved AS (UPDATE admissions a SET bed_id=$2,segment_start=now(),billed_days=a.billed_days+old.n FROM old WHERE a.id=old.id) \
         INSERT INTO charges(visit_id,item,cents) SELECT old.visit_id,b.ward||' ward bed x'||old.n,b.daily_cents*old.n FROM old JOIN beds b ON b.id=old.bed_id");
    exec(&db, sqlx::query(&sql).bind(x.admission_id).bind(x.bed_id)).await
}

async fn add_consent(State(db): Db, Body(c): Body) -> Reply {
    let given = c.given.trim().to_lowercase();
    if given != "yes" && given != "no" {
        return Err(bad("given must be yes or no"));
    }
    exec(&db, sqlx::query("INSERT INTO consents(patient_id,purpose,given) VALUES($1,$2,$3)")
        .bind(c.patient_id).bind(c.purpose.trim().to_string()).bind(given == "yes")).await
}

async fn consents(State(db): Db) -> Reply {
    list(&db, CONSENTS, &[]).await
}

pub fn routes(db: &PgPool) -> Router<PgPool> {
    const RECEPTION: &[&str] = &["reception"];
    const CLINICIAN: &[&str] = &["clinician"];
    const FRONT: &[&str] = &["reception", "clinician"];
    const CLINIC_LAB: &[&str] = &["clinician", "lab"];
    Router::new()
        .route("/api/patients", guard(db, RECEPTION, post(add_patient)).merge(guard(db, FRONT, get(patients))))
        .route("/api/patients/:id", guard(db, RECEPTION, put(edit_patient)))
        .route("/api/patients/:id/history", guard(db, CLINICIAN, get(history)))
        .route("/api/patients/:id/export", guard(db, ADMIN, get(export)))
        .route("/api/visits", guard(db, RECEPTION, post(start_visit)).merge(guard(db, &["reception", "clinician", "cashier"], get(visits))))
        .route("/api/visits/:id/triage", guard(db, CLINICIAN, put(triage)))
        .route("/api/visits/:id/consult", guard(db, CLINICIAN, put(consult)))
        .route("/api/prescriptions", guard(db, CLINICIAN, post(prescribe)))
        .route("/api/lab/tests", guard(db, CLINIC_LAB, get(lab_tests)))
        .route("/api/lab", guard(db, CLINIC_LAB, get(lab_orders)).merge(guard(db, CLINICIAN, post(order_test))))
        .route("/api/lab/:id", guard(db, &["lab"], put(lab_result)))
        .route("/api/appointments", guard(db, FRONT, get(appointments)).merge(guard(db, RECEPTION, post(book))))
        .route("/api/beds", guard(db, CLINICIAN, get(beds)))
        .route("/api/admissions", guard(db, CLINICIAN, post(admit)))
        .route("/api/admissions/:id/discharge", guard(db, CLINICIAN, post(discharge)))
        .route("/api/notes", guard(db, CLINICIAN, get(notes).post(add_note)))
        .route("/api/transfers", guard(db, CLINICIAN, post(transfer)))
        .route("/api/consents", guard(db, FRONT, get(consents).post(add_consent)))
}
