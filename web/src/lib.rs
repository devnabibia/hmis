//! The hospital desk, running in the browser.
mod format;
mod screens;

use std::cell::{Cell, RefCell};

use format::{heading, show, text};
use screens::{Screen, NUMERIC, OPTIONAL, SCREENS};
use serde_json::{Map, Value};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{Document, Element, Event, FormData, HtmlAnchorElement, HtmlButtonElement, HtmlElement,
    HtmlFormElement, HtmlInputElement, HtmlSelectElement, Request, RequestInit, Response, Url};

thread_local! {
    static SESSION: RefCell<String> = const { RefCell::new(String::new()) };
    // Set while the account must turn on two-step sign-in before doing anything else.
    static PENDING_ROLE: RefCell<String> = const { RefCell::new(String::new()) };
    static SEARCH_TIMER: Cell<i32> = const { Cell::new(0) };
}

type Result<T> = std::result::Result<T, String>;

fn js(e: JsValue) -> String {
    e.dyn_ref::<js_sys::Error>().map(|e| String::from(e.message())).unwrap_or_else(|| "something went wrong".into())
}

fn doc() -> Document {
    web_sys::window().and_then(|w| w.document()).expect("page")
}

fn find(selector: &str) -> Element {
    doc().query_selector(selector).ok().flatten().expect("element in index.html")
}

fn el<T: JsCast>(tag: &str, content: &str) -> T {
    let e = doc().create_element(tag).expect("valid tag");
    e.set_text_content(Some(content));
    e.unchecked_into()
}

fn add(parent: &Element, child: &Element) {
    let _ = parent.append_child(child);
}

fn say(message: &str) {
    find("p[role=status]").set_text_content(Some(message));
}

fn clear(selector: &str) {
    find(selector).set_inner_html("");
}

/// A listener that the browser frees along with its element.
fn listener(f: impl FnMut(Event) + 'static) -> js_sys::Function {
    Closure::<dyn FnMut(Event)>::new(f).into_js_value().unchecked_into()
}

async fn call(path: &str, method: &str, body: Option<&Map<String, Value>>) -> Result<Value> {
    let init = RequestInit::new();
    init.set_method(method);
    if let Some(b) = body {
        init.set_body(&Value::Object(b.clone()).to_string().into());
    }
    let request = Request::new_with_str_and_init(path, &init).map_err(js)?;
    let headers = request.headers();
    headers.set("Content-Type", "application/json").map_err(js)?;
    SESSION.with_borrow(|s| headers.set("Authorization", &format!("Bearer {s}"))).map_err(js)?;
    let window = web_sys::window().expect("window");
    let response: Response = JsFuture::from(window.fetch_with_request(&request)).await.map_err(js)?.unchecked_into();
    let content = JsFuture::from(response.text().map_err(js)?).await.map_err(js)?.as_string().unwrap_or_default();
    if !response.ok() {
        return Err(content);
    }
    serde_json::from_str(&content).map_err(|e| e.to_string())
}

async fn rows(path: &str) -> Result<Vec<Value>> {
    Ok(call(path, "GET", None).await?.as_array().cloned().unwrap_or_default())
}

async fn table(path: String) -> Result<()> {
    let rows = rows(&path).await?;
    let out = find(".t");
    out.set_inner_html("");
    let Some(keys) = rows.first().and_then(Value::as_object).map(|r| r.keys().cloned().collect::<Vec<_>>()) else {
        add(&out, &el("p", "No records yet."));
        return Ok(());
    };
    let table: Element = el("table", "");
    let head: Element = el("tr", "");
    for k in &keys {
        add(&head, &el("th", &heading(k)));
    }
    add(&table, &head);
    for row in &rows {
        let tr: Element = el("tr", "");
        for k in &keys {
            add(&tr, &el("td", &show(k, &row[k.as_str()])));
        }
        add(&table, &tr);
    }
    add(&out, &table);
    Ok(())
}

fn option(value: &str, content: &str) -> Element {
    let o: Element = el("option", content);
    let _ = o.set_attribute("value", value);
    o
}

fn words(field: &str) -> String {
    field.strip_suffix("_id").unwrap_or(field).replace('_', " ")
}

async fn fill(select: HtmlSelectElement, field: &'static str, screen: &'static str, query: String) -> Result<()> {
    let (mut path, key) = screens::source(field).map(|(p, k)| (p.to_string(), k)).expect("drop-down field");
    if !query.is_empty() {
        path = format!("{path}?q={}", String::from(js_sys::encode_uri_component(&query)));
    }
    let items: Vec<Element> = rows(&path).await?.iter()
        .filter(|r| screens::keep(field, r, screen))
        .map(|r| option(&text(&r[key]), &screens::label(field, r)))
        .collect();
    let what = words(field);
    select.set_inner_html("");
    add(&select, &option("", &if items.is_empty() { format!("No {what} to choose") } else { format!("Choose {what}") }));
    for i in &items {
        add(&select, i);
    }
    Ok(())
}

fn load(future: impl std::future::Future<Output = Result<()>> + 'static) {
    spawn_local(async move {
        if let Err(e) = future.await {
            say(&e);
        }
    });
}

/// The filled-in fields, typed the way the server expects them.
fn values(form: &HtmlFormElement, screen: &Screen) -> Map<String, Value> {
    let mut out = Map::new();
    let Ok(data) = FormData::new_with_form(form) else { return out };
    for &f in screen.fields {
        let v = data.get(f).as_string().unwrap_or_default();
        if v.is_empty() {
            continue;
        }
        let number = || v.parse::<f64>().unwrap_or(f64::NAN);
        if f == "amount" {
            out.insert("cents".into(), Value::from((number() * 100.0).round() as i64));
        } else if NUMERIC.contains(&f) {
            let n = number();
            out.insert(f.into(), if n.fract() == 0.0 { Value::from(n as i64) } else { Value::from(n) });
        } else {
            out.insert(f.into(), Value::from(v));
        }
    }
    out
}

/// Puts field values into a path. `None` if one is missing.
fn expand(template: &str, values: &Map<String, Value>) -> Option<String> {
    let mut parts = template.split('{');
    let mut out = parts.next()?.to_string();
    for part in parts {
        let (name, rest) = part.split_once('}')?;
        out += &text(values.get(name)?);
        out += rest;
    }
    Some(out)
}

fn records_path(screen: &Screen, values: &Map<String, Value>) -> String {
    let (first, fallback) = screen.show.split_once('|').unwrap_or((screen.show, ""));
    expand(first, values).unwrap_or_else(|| fallback.to_string())
}

fn refresh(form: &HtmlFormElement, screen: &'static Screen) {
    if !screen.show.is_empty() {
        load(table(records_path(screen, &values(form, screen))));
    }
}

fn download(name: &str, content: &str) -> Result<()> {
    let parts = js_sys::Array::of1(&content.into());
    let blob = web_sys::Blob::new_with_str_sequence(&parts).map_err(js)?;
    let url = Url::create_object_url_with_blob(&blob).map_err(js)?;
    let a: HtmlAnchorElement = el("a", "");
    a.set_href(&url);
    a.set_download(name);
    a.click();
    Url::revoke_object_url(&url).map_err(js)
}

async fn submit(form: HtmlFormElement, screen: &'static Screen) -> Result<()> {
    let sent = values(&form, screen);
    if !screen.download.is_empty() {
        let path = expand(screen.download, &sent).ok_or("choose a patient")?;
        let record = call(&path, "GET", None).await?;
        let pretty = serde_json::to_string_pretty(&record).map_err(|e| e.to_string())?;
        download(&format!("patient-{}.json", text(&sent["patient_id"])), &pretty)?;
        say("Downloaded. It holds patient data, so delete the copy when done.");
        return Ok(());
    }
    let path = expand(screen.path, &sent).ok_or("fill in the form")?;
    let reply = call(&path, screen.method, Some(&sent)).await?;
    let pending = PENDING_ROLE.with_borrow(Clone::clone);
    if screen.name == "Confirm two-step" && !pending.is_empty() {
        start(&pending, false);
        say("Two-step sign-in is on.");
        return Ok(());
    }
    if screen.name == "Set up two-step" {
        say(&format!("In your authenticator app, add this setup key (time based): {} . Then open \"Confirm two-step\".", text(&reply["secret"])));
    } else {
        say("Saved.");
    }
    form.reset(); // so the last patient is not reused by accident
    if !screen.show.is_empty() {
        table(records_path(screen, &sent)).await?;
    }
    for &field in screen.fields {
        if screens::source(field).is_some() {
            if let Some(select) = form.query_selector(&format!("select[name={field}]")).map_err(js)? {
                fill(select.unchecked_into(), field, screen.name, String::new()).await?;
            }
        }
    }
    Ok(())
}

fn open(name: &str) {
    let Some(screen) = SCREENS.iter().find(|s| s.name == name) else { return };
    let form: HtmlFormElement = el("form", "");
    // On these two screens a blank means "leave as it is" or "show the list".
    let required = |f: &str| match screen.name {
        "Correct patient" => f == "patient_id",
        "History" => false,
        _ => !OPTIONAL.contains(&f),
    };
    for &f in screen.fields {
        let label = words(f);
        let choices = screens::choices(f);
        if choices.is_some() || screens::source(f).is_some() {
            let select: HtmlSelectElement = el("select", "");
            select.set_name(f);
            select.set_required(required(f));
            let _ = select.set_attribute("aria-label", &label);
            match choices {
                Some(choices) => {
                    add(&select, &option("", &format!("Choose {label}")));
                    for c in choices {
                        add(&select, &option(c, c));
                    }
                }
                None => load(fill(select.clone(), f, screen.name, String::new())),
            }
            if f == "patient_id" || f == "visit_id" {
                let search: HtmlInputElement = el("input", "");
                search.set_placeholder("Search patient name or phone");
                let (target, screen_name) = (select.clone(), screen.name);
                search.set_oninput(Some(&listener(move |e: Event| {
                    let query = e.target().map(|t| t.unchecked_into::<HtmlInputElement>().value()).unwrap_or_default();
                    let window = web_sys::window().expect("window");
                    window.clear_timeout_with_handle(SEARCH_TIMER.get());
                    let target = target.clone();
                    let later = Closure::once_into_js(move || load(fill(target, f, screen_name, query)));
                    if let Ok(id) = window.set_timeout_with_callback_and_timeout_and_arguments_0(later.unchecked_ref(), 300) {
                        SEARCH_TIMER.set(id);
                    }
                })));
                add(&form, &search);
            }
            if screen.name == "History" {
                let form = form.clone();
                select.set_onchange(Some(&listener(move |_| refresh(&form, screen))));
            }
            add(&form, &select);
        } else {
            let input: HtmlInputElement = el("input", "");
            input.set_name(f);
            input.set_placeholder(&label);
            input.set_required(required(f));
            input.set_type(match f {
                "password" | "new_password" => "password",
                "dob" | "from" | "to" => "date",
                "at" => "datetime-local",
                _ if NUMERIC.contains(&f) => "number",
                _ => "text",
            });
            input.set_step("any");
            add(&form, &input);
        }
    }
    if !screen.method.is_empty() || !screen.download.is_empty() {
        add(&form, &el("button", if screen.download.is_empty() { "Save" } else { "Download" }));
    }
    if !screen.show.is_empty() {
        let button: HtmlButtonElement = el("button", "Show records");
        button.set_type("button");
        let form_ = form.clone();
        button.set_onclick(Some(&listener(move |_| refresh(&form_, screen))));
        add(&form, &button);
    }
    let target = form.clone();
    form.set_onsubmit(Some(&listener(move |e: Event| {
        e.prevent_default();
        let form = target.clone();
        let save: Option<HtmlButtonElement> = form.query_selector("button:not([type=button])").ok().flatten().map(JsCast::unchecked_into);
        if let Some(b) = &save {
            b.set_disabled(true); // stops a double click saving twice
        }
        spawn_local(async move {
            if let Err(e) = submit(form, screen).await {
                say(&e);
            }
            if let Some(b) = save {
                b.set_disabled(false);
            }
        });
    })));
    clear("main");
    let main = find("main");
    add(&main, &el("h2", screen.name));
    add(&main, &form);
    clear(".t");
    say("");
    let buttons = find("nav").children();
    for i in 0..buttons.length() {
        if let Some(b) = buttons.item(i) {
            let current = b.text_content().as_deref() == Some(screen.name);
            let _ = b.set_attribute("aria-current", &current.to_string());
        }
    }
}

fn nav_group(name: &str) -> &'static str {
    match name {
        "Register" | "Correct patient" | "Start visit" | "Appointments" | "Consent" | "History" => "Patients",
        "Triage" | "Consult" | "Admit" | "Discharge" | "Add prescription" | "Nursing note" | "Transfer bed" | "Order test" => "Clinical care",
        "Lab results" | "New lab test" | "Test price" => "Laboratory",
        "Pharmacy" | "Receive stock" | "New drug" | "Drug price" => "Pharmacy & stock",
        "Billing" | "New claim" | "Submit claim" | "Claim result" | "New insurer" | "Consultation fee" | "Bill credit" => "Billing & insurance",
        "New bed" | "Bed price" => "Wards & beds",
        "Today" | "Report" | "Export record" | "Add user" | "Disable user" | "Audit log" | "Reset two-step" | "Reset password" => "Reports & administration",
        _ => "Account",
    }
}

fn start(role: &str, setup: bool) {
    PENDING_ROLE.set(if setup { role.to_string() } else { String::new() });
    let names = if setup { vec!["Set up two-step", "Confirm two-step", "My password"] } else { screens::menu(role) };
    clear("nav");
    let nav = find("nav");
    let groups = ["Patients", "Clinical care", "Laboratory", "Pharmacy & stock", "Billing & insurance", "Wards & beds", "Reports & administration", "Account"];
    for group in groups {
        let members: Vec<&'static str> = names.iter().copied().filter(|name| nav_group(name) == group).collect();
        if members.is_empty() { continue; }
        let section: Element = el("details", "");
        let _ = section.set_attribute("class", "nav-group");
        let summary: Element = el("summary", group);
        add(&section, &summary);
        for name in members {
            let button: HtmlElement = el("button", name);
            button.set_onclick(Some(&listener(move |_| open(name))));
            add(&section, &button);
        }
        add(&nav, &section);
    }
    if let Some(first) = names.first() {
        open(first);
    }
}

async fn sign_in(form: HtmlFormElement) -> Result<()> {
    SESSION.set(String::new());
    clear("nav");
    clear("main");
    clear(".t");
    say("Signing in…");
    let data = FormData::new_with_form(&form).map_err(js)?;
    let mut body = Map::new();
    for f in ["username", "password", "code"] {
        body.insert(f.into(), Value::from(data.get(f).as_string().unwrap_or_default()));
    }
    let user = call("/api/login", "POST", Some(&body)).await?;
    SESSION.set(text(&user["token"]));
    form.reset();
    let setup = user["setup"].as_bool().unwrap_or(false);
    start(&text(&user["role"]), setup);
    say(if setup { "Set up two-step sign-in to continue." } else { "Signed in." });
    Ok(())
}

#[wasm_bindgen(start)]
pub fn run() {
    let logout: HtmlElement = find("#logout").unchecked_into();
    // Reload afterwards so no patient data stays on a shared screen.
    logout.set_onclick(Some(&listener(|_| {
        spawn_local(async {
            let _ = call("/api/logout", "POST", None).await;
            if let Some(w) = web_sys::window() {
                let _ = w.location().reload();
            }
        });
    })));
    let login: HtmlFormElement = find("#login").unchecked_into();
    login.set_onsubmit(Some(&listener(|e: Event| {
        e.prevent_default();
        if let Some(form) = e.target() {
            load(sign_in(form.unchecked_into()));
        }
    })));
}
