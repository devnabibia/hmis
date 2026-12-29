//! How values are written on screen.
use js_sys::{Array, Date, Intl, Object, Reflect};
use serde_json::Value;
use wasm_bindgen::JsValue;

fn options(key: &str, value: JsValue) -> Object {
    let o = Object::new();
    let _ = Reflect::set(&o, &key.into(), &value);
    o
}

pub fn text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn money(cents: f64) -> String {
    let format = Intl::NumberFormat::new(&Array::of1(&"en-KE".into()), &options("minimumFractionDigits", 2.into()));
    format.format()
        .call1(&JsValue::UNDEFINED, &(cents / 100.0).into())
        .ok().and_then(|v| v.as_string()).unwrap_or_default()
}

/// True for `YYYY-MM-DDT...` ending in `Z` or `+hh:mm`.
fn has_zone(s: &str) -> bool {
    let b = s.as_bytes();
    let dated = b.len() > 11 && b[4] == b'-' && b[7] == b'-' && b[10] == b'T';
    let offset = b.len() > 6 && matches!(b[b.len() - 6], b'+' | b'-') && b[b.len() - 3] == b':';
    dated && (s.ends_with('Z') || offset)
}

pub fn show(key: &str, v: &Value) -> String {
    if v.is_null() {
        return String::new();
    }
    if key.ends_with("cents") {
        return money(v.as_f64().unwrap_or(0.0));
    }
    let s = text(v);
    if has_zone(&s) {
        let zone = options("timeZone", "Africa/Nairobi".into());
        return Date::new(&s.as_str().into()).to_locale_string("en-GB", &zone).into();
    }
    let b = s.as_bytes();
    if b.len() > 10 && b[4] == b'-' && b[7] == b'-' && b[10] == b'T' {
        return s.replacen('T', " ", 1);
    }
    s
}

pub fn heading(key: &str) -> String {
    let k = match key.strip_suffix("cents") {
        Some(rest) => format!("{} KSh", rest.strip_suffix('_').unwrap_or(rest)),
        None => key.to_string(),
    };
    let k = k.replace('_', " ").trim().to_string();
    if k.is_empty() { "KSh".into() } else { k }
}
