//! Pharmacy, billing, claims, prices and reports.
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::Router;
use sqlx::PgPool;
use std::collections::HashMap;

use crate::auth::{guard, ADMIN};
use crate::http::{exec, json_text, list, ok, Body, Fail, Reply, BAD};

type Db = State<PgPool>;
type Id = Path<String>;

const PAYERS: &str = r#"SELECT * FROM payers ORDER BY id"#;
const CLAIMS: &str = r#"SELECT c.id,c.visit_id,pt.name AS patient,p.name AS payer,c.member_no,c.icd11,v.diagnosis,c.status,c.claimed_cents,c.paid_cents,c.note FROM claims c JOIN payers p ON p.id=c.payer_id JOIN visits v ON v.id=c.visit_id JOIN patients pt ON pt.id=v.patient_id ORDER BY c.id DESC LIMIT 100"#;
const NEWCLAIM: &str = r#"INSERT INTO claims(visit_id,payer_id,member_no,icd11) SELECT v.id,p.id,$3,$4 FROM visits v, payers p
			WHERE v.id=$1 AND p.id=$2 AND v.status='consulted' AND (p.kind<>'sha' OR $4<>'')"#;
const REPORT: &str = r#"WITH d AS (SELECT (now() AT TIME ZONE 'Africa/Nairobi')::date AS day)
		SELECT (SELECT count(*) FROM visits,d WHERE (created AT TIME ZONE 'Africa/Nairobi')::date=day) AS visits_today,
		(SELECT coalesce(sum(cents),0) FROM payments,d WHERE (created AT TIME ZONE 'Africa/Nairobi')::date=day) AS collected_cents,
		(SELECT coalesce(sum(cents),0) FROM charges)-(SELECT coalesce(sum(cents),0) FROM payments) AS unpaid_cents,
		(SELECT count(*) FROM drugs WHERE stock<50) AS low_stock_drugs"#;
const RANGE: &str = r#"WITH d AS (SELECT $1::text::date AS a, $2::text::date AS b)
			SELECT 'Visits' AS measure, count(*)::text AS value FROM visits,d WHERE (created AT TIME ZONE 'Africa/Nairobi')::date BETWEEN a AND b
			UNION ALL SELECT 'Charged (KSh)', (coalesce(sum(cents),0)/100.0)::numeric(14,2)::text FROM charges,d WHERE (created AT TIME ZONE 'Africa/Nairobi')::date BETWEEN a AND b
			UNION ALL SELECT 'Collected by '||method||' (KSh)', (sum(cents)/100.0)::numeric(14,2)::text FROM payments,d WHERE (created AT TIME ZONE 'Africa/Nairobi')::date BETWEEN a AND b GROUP BY method"#;

const DUE: &str = "coalesce((SELECT sum(cents) FROM charges WHERE visit_id=c.visit_id),0)-coalesce((SELECT sum(cents) FROM payments WHERE visit_id=c.visit_id),0)";

async fn drugs(State(db): Db) -> Reply {
    list(&db, "SELECT * FROM drugs ORDER BY name", &[]).await
}

async fn pending(State(db): Db) -> Reply {
    list(&db, "SELECT p.id,p.visit_id,pt.name AS patient,d.name,p.qty,p.instructions FROM prescriptions p JOIN drugs d ON d.id=p.drug_id JOIN visits v ON v.id=p.visit_id JOIN patients pt ON pt.id=v.patient_id WHERE NOT p.dispensed ORDER BY p.id", &[]).await
}

// One transaction: a prescription is dispensed once, and stock never goes negative.
async fn dispense(State(db): Db, Path(id): Path<i32>) -> Reply {
    let mut tx = db.begin().await?;
    let (visit, drug, qty): (i32, i32, i32) = sqlx::query_as("UPDATE prescriptions SET dispensed=true WHERE id=$1 AND NOT dispensed RETURNING visit_id,drug_id,qty")
        .bind(id).fetch_optional(&mut *tx).await?
        .ok_or(Fail(StatusCode::CONFLICT, "already dispensed or not found"))?;
    let (name, price): (String, i64) = sqlx::query_as("UPDATE drugs SET stock=stock-$1 WHERE id=$2 AND stock>=$1 RETURNING name,price_cents")
        .bind(qty).bind(drug).fetch_optional(&mut *tx).await?
        .ok_or(Fail(StatusCode::CONFLICT, "not enough stock"))?;
    sqlx::query("INSERT INTO charges(visit_id,item,cents) VALUES($1,$2,$3)")
        .bind(visit).bind(format!("{name} x{qty}")).bind(price * i64::from(qty))
        .execute(&mut *tx).await?;
    tx.commit().await?;
    ok()
}

async fn bill(State(db): Db, Path(id): Id) -> Reply {
    list(&db, "SELECT item,cents FROM charges WHERE visit_id=$1::int UNION ALL SELECT 'Paid ('||method||')',-cents FROM payments WHERE visit_id=$1::int", &[&id]).await
}

async fn pay(State(db): Db, Path(id): Path<i32>, Body(p): Body) -> Reply {
    let cents = p.cents.unwrap_or(0);
    if !["cash", "mobile", "insurance"].contains(&p.method.as_str()) {
        return Err(Fail(StatusCode::BAD_REQUEST, "method must be cash, mobile or insurance"));
    }
    let mut tx = db.begin().await?;
    // Lock the visit so two cashiers cannot both pay the same balance.
    sqlx::query("SELECT id FROM visits WHERE id=$1 FOR UPDATE").bind(id).execute(&mut *tx).await?;
    let due: i64 = sqlx::query_scalar("SELECT (coalesce((SELECT sum(cents) FROM charges WHERE visit_id=$1),0)-coalesce((SELECT sum(cents) FROM payments WHERE visit_id=$1),0))::bigint")
        .bind(id).fetch_one(&mut *tx).await?;
    if cents <= 0 || cents > due {
        return Ok((StatusCode::CONFLICT, format!("balance is {due} cents")).into_response());
    }
    sqlx::query("INSERT INTO payments(visit_id,cents,method) VALUES($1,$2,$3)")
        .bind(id).bind(cents).bind(p.method).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(json_text(serde_json::json!({"balance_cents": due - cents}).to_string()))
}

async fn receive_stock(State(db): Db, Body(b): Body) -> Reply {
    if b.qty <= 0 {
        return Err(Fail(StatusCode::BAD_REQUEST, "qty must be above zero"));
    }
    exec(&db, sqlx::query("UPDATE drugs SET stock=stock+$1 WHERE id=$2").bind(b.qty).bind(b.drug_id)).await
}

async fn payers(State(db): Db) -> Reply {
    list(&db, PAYERS, &[]).await
}

// Claims are only recorded. Nothing is sent to any insurer.
async fn claims(State(db): Db) -> Reply {
    list(&db, CLAIMS, &[]).await
}

async fn new_claim(State(db): Db, Body(b): Body) -> Reply {
    exec(&db, sqlx::query(NEWCLAIM).bind(b.visit_id).bind(b.payer_id)
        .bind(b.member_no.trim().to_string()).bind(b.icd11.trim().to_string())).await
}

// The amount is fixed at submission, after any inpatient stay has ended.
async fn submit(State(db): Db, Path(id): Id) -> Reply {
    let sql = format!("UPDATE claims c SET status='submitted',claimed_cents={DUE} WHERE c.id=$1::int AND c.status IN ('draft','rejected') AND {DUE}>0 \
        AND NOT EXISTS(SELECT 1 FROM admissions a WHERE a.visit_id=c.visit_id AND a.discharged IS NULL)");
    exec(&db, sqlx::query(&sql).bind(id)).await
}

// cents=0 records a rejection. A payment also goes on the patient's bill.
async fn settle(State(db): Db, Path(id): Id, Body(b): Body) -> Reply {
    let Some(cents) = b.cents.filter(|c| *c >= 0) else {
        return Err(Fail(StatusCode::BAD_REQUEST, "enter the amount paid in cents, or 0 if rejected"));
    };
    const REFUSED: Fail = Fail(StatusCode::CONFLICT, "claim is not submitted, or the amount exceeds what is owed");
    let mut tx = db.begin().await?;
    // Locking the visit stops a cashier payment landing at the same moment.
    let visit: i32 = sqlx::query_scalar("SELECT v.id FROM visits v JOIN claims c ON c.visit_id=v.id WHERE c.id=$1::int FOR UPDATE OF v")
        .bind(&id).fetch_optional(&mut *tx).await?.ok_or(REFUSED)?;
    let sql = format!("SELECT ({DUE})::bigint,c.claimed_cents FROM claims c WHERE c.id=$1::int AND c.status='submitted' FOR UPDATE");
    let (owed, claimed): (i64, i64) = sqlx::query_as(&sql).bind(&id).fetch_optional(&mut *tx).await?.ok_or(REFUSED)?;
    if cents > owed || cents > claimed {
        return Err(REFUSED);
    }
    sqlx::query("UPDATE claims SET status=$1,paid_cents=$2,note=$3 WHERE id=$4::int")
        .bind(if cents == 0 { "rejected" } else { "paid" }).bind(cents).bind(b.note).bind(&id).execute(&mut *tx).await?;
    if cents > 0 {
        sqlx::query("INSERT INTO payments(visit_id,cents,method) VALUES($1,$2,'insurance')")
            .bind(visit).bind(cents).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    ok()
}

// A credit is a new negative line with a reason, so the original charge stays visible.
async fn credit(State(db): Db, Body(x): Body) -> Reply {
    const REFUSED: Fail = Fail(StatusCode::CONFLICT, "give a reason and an amount no larger than what is owed");
    let (cents, reason) = (price(&x)?, x.reason.trim());
    let mut tx = db.begin().await?;
    sqlx::query("SELECT id FROM visits WHERE id=$1 FOR UPDATE").bind(x.visit_id).execute(&mut *tx).await?;
    let owed: i64 = sqlx::query_scalar("SELECT (coalesce((SELECT sum(cents) FROM charges WHERE visit_id=$1),0)-coalesce((SELECT sum(cents) FROM payments WHERE visit_id=$1),0))::bigint")
        .bind(x.visit_id).fetch_one(&mut *tx).await?;
    if reason.is_empty() || cents <= 0 || cents > owed {
        return Err(REFUSED);
    }
    sqlx::query("INSERT INTO charges(visit_id,item,cents) VALUES($1,'Credit: '||$2,$3)")
        .bind(x.visit_id).bind(reason).bind(-cents).execute(&mut *tx).await?;
    tx.commit().await?;
    ok()
}

// Setup: admin only. Blank names are refused by the WHERE clause.
fn price(b: &crate::http::In) -> Result<i64, Fail> {
    match b.cents.unwrap_or(0) {
        c if c < 0 => Err(Fail(StatusCode::BAD_REQUEST, "amount cannot be negative")),
        c => Ok(c),
    }
}

macro_rules! setup {
    ($name:ident, $sql:expr, |$b:ident| $($bind:expr),+) => {
        async fn $name(State(db): Db, Body($b): Body) -> Reply {
            let q = sqlx::query($sql)$(.bind($bind))+;
            exec(&db, q).await
        }
    };
}

setup!(new_drug, "INSERT INTO drugs(name,price_cents,stock) SELECT $1,$2,0 WHERE $1<>''", |b| b.name.trim().to_string(), price(&b)?);
setup!(new_test, "INSERT INTO lab_tests(name,price_cents) SELECT $1,$2 WHERE $1<>''", |b| b.name.trim().to_string(), price(&b)?);
setup!(new_bed, "INSERT INTO beds(ward,label,daily_cents) SELECT $1,$2,$3 WHERE $1<>'' AND $2<>''", |b| b.ward.clone(), b.label.clone(), price(&b)?);
setup!(new_insurer, "INSERT INTO payers(name,kind) SELECT $1,'private' WHERE $1<>''", |b| b.name.trim().to_string());
setup!(fee, "UPDATE settings SET cents=$1 WHERE key='consultation_fee'", |b| price(&b)?);
setup!(drug_price, "UPDATE drugs SET price_cents=$1 WHERE id=$2", |b| price(&b)?, b.drug_id);
setup!(test_price, "UPDATE lab_tests SET price_cents=$1 WHERE id=$2", |b| price(&b)?, b.test_id);
setup!(bed_price, "UPDATE beds SET daily_cents=$1 WHERE id=$2", |b| price(&b)?, b.bed_id);

async fn today(State(db): Db) -> Reply {
    list(&db, REPORT, &[]).await
}

async fn range(State(db): Db, Query(p): Query<HashMap<String, String>>) -> Reply {
    let (Some(from), Some(to)) = (p.get("from"), p.get("to")) else { return Err(BAD) };
    list(&db, RANGE, &[from, to]).await
}

pub fn routes(db: &PgPool) -> Router<PgPool> {
    const PHARMACIST: &[&str] = &["pharmacist"];
    const CASHIER: &[&str] = &["cashier"];
    Router::new()
        .route("/api/rx/drugs", guard(db, &["pharmacist", "clinician"], get(drugs)))
        .route("/api/rx/pending", guard(db, PHARMACIST, get(pending)))
        .route("/api/rx/:id/dispense", guard(db, PHARMACIST, post(dispense)))
        .route("/api/stock", guard(db, PHARMACIST, post(receive_stock)))
        .route("/api/bill/:id", guard(db, CASHIER, get(bill)))
        .route("/api/bill/:id/pay", guard(db, CASHIER, post(pay)))
        .route("/api/payers", guard(db, CASHIER, get(payers)))
        .route("/api/claims", guard(db, CASHIER, get(claims).post(new_claim)))
        .route("/api/claims/:id/submit", guard(db, CASHIER, post(submit)))
        .route("/api/claims/:id/settle", guard(db, CASHIER, post(settle)))
        .route("/api/credits", guard(db, ADMIN, post(credit)))
        .route("/api/setup/drugs", guard(db, ADMIN, post(new_drug)))
        .route("/api/setup/tests", guard(db, ADMIN, post(new_test)))
        .route("/api/setup/beds", guard(db, ADMIN, post(new_bed)))
        .route("/api/setup/insurers", guard(db, ADMIN, post(new_insurer)))
        .route("/api/setup/fee", guard(db, ADMIN, post(fee)))
        .route("/api/setup/drug-price", guard(db, ADMIN, post(drug_price)))
        .route("/api/setup/test-price", guard(db, ADMIN, post(test_price)))
        .route("/api/setup/bed-price", guard(db, ADMIN, post(bed_price)))
        .route("/api/report", guard(db, ADMIN, get(today)))
        .route("/api/report/range", guard(db, ADMIN, get(range)))
}
