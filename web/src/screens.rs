//! What each screen asks for and where it sends it.
use crate::format::{money, text};
use serde_json::Value;

pub struct Screen {
    pub name: &'static str,
    pub fields: &'static [&'static str],
    /// Empty when the screen only shows records.
    pub method: &'static str,
    pub path: &'static str,
    /// Where "Show records" reads from. `a|b` uses `b` while a `{field}` in `a` is blank.
    pub show: &'static str,
    pub download: &'static str,
}

const fn screen(name: &'static str, fields: &'static [&'static str], method: &'static str, path: &'static str, show: &'static str) -> Screen {
    Screen { name, fields, method, path, show, download: "" }
}

pub const SCREENS: &[Screen] = &[
    screen("Register", &["name", "phone", "sex", "dob"], "POST", "/api/patients", "/api/patients"),
    screen("Start visit", &["patient_id"], "POST", "/api/visits", "/api/visits"),
    screen("Triage", &["visit_id", "temp_c", "bp", "weight_kg"], "PUT", "/api/visits/{visit_id}/triage", "/api/visits"),
    screen("Consult", &["visit_id", "diagnosis", "notes", "drug_id", "qty", "instructions"], "PUT", "/api/visits/{visit_id}/consult", "/api/rx/drugs"),
    screen("Order test", &["visit_id", "test_id"], "POST", "/api/lab", "/api/lab/tests"),
    screen("Lab results", &["order_id", "result"], "PUT", "/api/lab/{order_id}", "/api/lab"),
    screen("Appointments", &["patient_id", "at", "reason"], "POST", "/api/appointments", "/api/appointments"),
    screen("Receive stock", &["drug_id", "qty"], "POST", "/api/stock", "/api/rx/drugs"),
    screen("Today", &[], "", "", "/api/report"),
    screen("Add user", &["username", "password", "role"], "POST", "/api/users", "/api/users"),
    screen("Disable user", &["user_id"], "POST", "/api/users/{user_id}/disable", "/api/users"),
    screen("Audit log", &[], "", "", "/api/audit"),
    screen("Admit", &["visit_id", "bed_id"], "POST", "/api/admissions", "/api/beds"),
    screen("Discharge", &["admission_id", "summary"], "POST", "/api/admissions/{admission_id}/discharge", "/api/beds"),
    screen("New claim", &["visit_id", "payer_id", "member_no", "icd11"], "POST", "/api/claims", "/api/payers"),
    screen("Submit claim", &["claim_id"], "POST", "/api/claims/{claim_id}/submit", "/api/claims"),
    screen("Claim result", &["claim_id", "amount", "note"], "POST", "/api/claims/{claim_id}/settle", "/api/claims"),
    screen("History", &["patient_id"], "", "", "/api/patients/{patient_id}/history|/api/patients"),
    screen("Correct patient", &["patient_id", "name", "phone", "sex", "dob"], "PUT", "/api/patients/{patient_id}", "/api/patients"),
    screen("Consent", &["patient_id", "purpose", "given"], "POST", "/api/consents", "/api/consents"),
    screen("My password", &["password", "new_password"], "POST", "/api/password", ""),
    screen("Set up two-step", &["password"], "POST", "/api/mfa/setup", ""),
    screen("Confirm two-step", &["code"], "POST", "/api/mfa/enable", ""),
    screen("Reset two-step", &["user_id"], "POST", "/api/users/{user_id}/mfa-reset", "/api/users"),
    screen("Reset password", &["user_id", "new_password"], "POST", "/api/users/{user_id}/password", "/api/users"),
    screen("Add prescription", &["visit_id", "drug_id", "qty", "instructions"], "POST", "/api/prescriptions", "/api/rx/drugs"),
    screen("Nursing note", &["admission_id", "note"], "POST", "/api/notes", "/api/notes"),
    screen("Transfer bed", &["admission_id", "bed_id"], "POST", "/api/transfers", "/api/beds"),
    screen("New drug", &["name", "amount"], "POST", "/api/setup/drugs", "/api/rx/drugs"),
    screen("Drug price", &["drug_id", "amount"], "POST", "/api/setup/drug-price", "/api/rx/drugs"),
    screen("New lab test", &["name", "amount"], "POST", "/api/setup/tests", "/api/lab/tests"),
    screen("Test price", &["test_id", "amount"], "POST", "/api/setup/test-price", "/api/lab/tests"),
    screen("New bed", &["ward", "label", "amount"], "POST", "/api/setup/beds", "/api/beds"),
    screen("Bed price", &["bed_id", "amount"], "POST", "/api/setup/bed-price", "/api/beds"),
    screen("New insurer", &["name"], "POST", "/api/setup/insurers", "/api/payers"),
    screen("Consultation fee", &["amount"], "POST", "/api/setup/fee", ""),
    screen("Bill credit", &["visit_id", "amount", "reason"], "POST", "/api/credits", "/api/visits"),
    screen("Report", &["from", "to"], "", "", "/api/report/range?from={from}&to={to}"),
    Screen { name: "Export record", fields: &["patient_id"], method: "", path: "", show: "", download: "/api/patients/{patient_id}/export" },
    screen("Pharmacy", &["prescription_id"], "POST", "/api/rx/{prescription_id}/dispense", "/api/rx/pending"),
    screen("Billing", &["visit_id", "amount", "method"], "POST", "/api/bill/{visit_id}/pay", "/api/bill/{visit_id}|/api/visits"),
];

/// Which screens each role sees. The server still checks every request.
pub fn menu(role: &str) -> Vec<&'static str> {
    match role {
        "reception" => vec!["Register", "Correct patient", "Start visit", "Appointments", "Consent", "My password", "Set up two-step", "Confirm two-step"],
        "clinician" => vec!["Triage", "Order test", "Lab results", "History", "Consult", "Admit", "Discharge", "Add prescription", "Nursing note", "Transfer bed", "Consent", "My password", "Set up two-step", "Confirm two-step"],
        "lab" => vec!["Lab results", "My password", "Set up two-step", "Confirm two-step"],
        "pharmacist" => vec!["Pharmacy", "Receive stock", "My password", "Set up two-step", "Confirm two-step"],
        "cashier" => vec!["Billing", "New claim", "Submit claim", "Claim result", "My password", "Set up two-step", "Confirm two-step"],
        "admin" => SCREENS.iter().map(|s| s.name).collect(),
        _ => vec![],
    }
}

pub fn choices(field: &str) -> Option<&'static [&'static str]> {
    Some(match field {
        "sex" => &["F", "M"],
        "method" => &["cash", "mobile", "insurance"],
        "given" => &["yes", "no"],
        "role" => &["reception", "clinician", "lab", "pharmacist", "cashier", "admin"],
        _ => return None,
    })
}

pub const NUMERIC: &[&str] = &["patient_id", "visit_id", "prescription_id", "drug_id", "qty", "test_id", "order_id", "user_id", "payer_id", "claim_id", "bed_id", "admission_id", "temp_c", "weight_kg", "amount"];
pub const OPTIONAL: &[&str] = &["phone", "sex", "dob", "notes", "instructions", "icd11", "note", "bp", "temp_c", "weight_kg", "drug_id", "qty", "reason"];

/// Where the options of a drop-down come from: (path, id column).
pub fn source(field: &str) -> Option<(&'static str, &'static str)> {
    Some(match field {
        "patient_id" => ("/api/patients", "id"),
        "visit_id" => ("/api/visits", "id"),
        "prescription_id" => ("/api/rx/pending", "id"),
        "drug_id" => ("/api/rx/drugs", "id"),
        "test_id" => ("/api/lab/tests", "id"),
        "order_id" => ("/api/lab", "id"),
        "bed_id" => ("/api/beds", "id"),
        "admission_id" => ("/api/beds", "admission_id"),
        "payer_id" => ("/api/payers", "id"),
        "claim_id" => ("/api/claims", "id"),
        "user_id" => ("/api/users", "id"),
        _ => return None,
    })
}

/// Which rows make sense on each screen. The server enforces the same rules.
pub fn keep(field: &str, r: &Value, screen: &str) -> bool {
    let status = text(&r["status"]);
    match field {
        "visit_id" => match screen {
            "Triage" => status == "waiting",
            "Consult" => status == "waiting" || status == "triaged",
            "Admit" | "Add prescription" | "New claim" => status == "consulted",
            _ => true,
        },
        "order_id" => r["result"].is_null(),
        "bed_id" => screen == "Bed price" || r["admission_id"].is_null(),
        "admission_id" => !r["admission_id"].is_null(),
        "claim_id" if screen == "Claim result" => status == "submitted",
        "claim_id" => status == "draft" || status == "rejected",
        _ => true,
    }
}

pub fn label(field: &str, r: &Value) -> String {
    let t = |k: &str| text(&r[k]);
    let or = |k: &str, other: &str| if t(k).is_empty() { other.to_string() } else { t(k) };
    match field {
        "patient_id" => format!("{} · {} · born {} · #{}", t("name"), or("phone", "no phone"), or("dob", "?"), t("id")),
        "visit_id" => {
            let due = r["due_cents"].as_f64().unwrap_or(0.0);
            let owes = if due > 0.0 { format!(" · owes KSh {}", money(due)) } else { String::new() };
            format!("{} · visit {} · {} · {}{owes}", t("name"), t("id"), t("date"), t("status"))
        }
        "prescription_id" => format!("{} · {} x{} · visit {}", t("patient"), t("name"), t("qty"), t("visit_id")),
        "drug_id" => format!("{} ({} in stock)", t("name"), t("stock")),
        "order_id" => format!("{} · {} · visit {}", t("patient"), t("name"), t("visit_id")),
        "bed_id" => format!("{} {}", t("ward"), t("label")),
        "admission_id" => format!("{} · {} {}", t("patient"), t("ward"), t("label")),
        "claim_id" => format!("{} · {} · claim {} · {}", t("patient"), t("payer"), t("id"), t("status")),
        "user_id" => format!("{} ({})", t("username"), t("role")),
        _ => t("name"),
    }
}
