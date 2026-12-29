type Row = Record<string, unknown>;
type Step = { download?: (v: Row) => string; fields: string[]; method?: string; path: (v: Row) => string; show?: (v: Row) => string; result?: (r: Row) => string };

const numeric = ["patient_id", "visit_id", "prescription_id", "drug_id", "qty", "test_id", "order_id", "user_id", "payer_id", "claim_id", "bed_id", "admission_id", "temp_c", "weight_kg", "amount"];
const screens: Record<string, Step> = {
  "Register": { fields: ["name", "phone", "sex", "dob"], method: "POST", path: () => "/api/patients", show: () => "/api/patients" },
  "Start visit": { fields: ["patient_id"], method: "POST", path: () => "/api/visits", show: () => "/api/visits" },
  "Triage": { fields: ["visit_id", "temp_c", "bp", "weight_kg"], method: "PUT", path: v => `/api/visits/${v.visit_id}/triage`, show: () => "/api/visits" },
  "Consult": { fields: ["visit_id", "diagnosis", "notes", "drug_id", "qty", "instructions"], method: "PUT", path: v => `/api/visits/${v.visit_id}/consult`, show: () => "/api/rx/drugs" },
  "Order test": { fields: ["visit_id", "test_id"], method: "POST", path: () => "/api/lab", show: () => "/api/lab/tests" },
  "Lab results": { fields: ["order_id", "result"], method: "PUT", path: v => `/api/lab/${v.order_id}`, show: () => "/api/lab" },
  "Appointments": { fields: ["patient_id", "at", "reason"], method: "POST", path: () => "/api/appointments", show: () => "/api/appointments" },
  "Receive stock": { fields: ["drug_id", "qty"], method: "POST", path: () => "/api/stock", show: () => "/api/rx/drugs" },
  "Today": { fields: [], path: () => "", show: () => "/api/report" },
  "Add user": { fields: ["username", "password", "role"], method: "POST", path: () => "/api/users", show: () => "/api/users" },
  "Disable user": { fields: ["user_id"], method: "POST", path: v => `/api/users/${v.user_id}/disable`, show: () => "/api/users" },
  "Audit log": { fields: [], path: () => "", show: () => "/api/audit" },
  "Admit": { fields: ["visit_id", "bed_id"], method: "POST", path: () => "/api/admissions", show: () => "/api/beds" },
  "Discharge": { fields: ["admission_id", "summary"], method: "POST", path: v => `/api/admissions/${v.admission_id}/discharge`, show: () => "/api/beds" },
  "New claim": { fields: ["visit_id", "payer_id", "member_no", "icd11"], method: "POST", path: () => "/api/claims", show: () => "/api/payers" },
  "Submit claim": { fields: ["claim_id"], method: "POST", path: v => `/api/claims/${v.claim_id}/submit`, show: () => "/api/claims" },
  "Claim result": { fields: ["claim_id", "amount", "note"], method: "POST", path: v => `/api/claims/${v.claim_id}/settle`, show: () => "/api/claims" },
  "History": { fields: ["patient_id"], path: () => "", show: v => v.patient_id ? `/api/patients/${v.patient_id}/history` : "/api/patients" },
  "Correct patient": { fields: ["patient_id", "name", "phone", "sex", "dob"], method: "PUT", path: v => `/api/patients/${v.patient_id}`, show: () => "/api/patients" },
  "Consent": { fields: ["patient_id", "purpose", "given"], method: "POST", path: () => "/api/consents", show: () => "/api/consents" },
  "My password": { fields: ["password", "new_password"], method: "POST", path: () => "/api/password" },
  "Set up two-step": { fields: ["password"], method: "POST", path: () => "/api/mfa/setup", result: r => `In your authenticator app, add this setup key (time based): ${r.secret} . Then open "Confirm two-step".` },
  "Confirm two-step": { fields: ["code"], method: "POST", path: () => "/api/mfa/enable" },
  "Reset two-step": { fields: ["user_id"], method: "POST", path: v => `/api/users/${v.user_id}/mfa-reset`, show: () => "/api/users" },
  "Reset password": { fields: ["user_id", "new_password"], method: "POST", path: v => `/api/users/${v.user_id}/password`, show: () => "/api/users" },
  "Add prescription": { fields: ["visit_id", "drug_id", "qty", "instructions"], method: "POST", path: () => "/api/prescriptions", show: () => "/api/rx/drugs" },
  "Nursing note": { fields: ["admission_id", "note"], method: "POST", path: () => "/api/notes", show: () => "/api/notes" },
  "Transfer bed": { fields: ["admission_id", "bed_id"], method: "POST", path: () => "/api/transfers", show: () => "/api/beds" },
  "New drug": { fields: ["name", "amount"], method: "POST", path: () => "/api/setup/drugs", show: () => "/api/rx/drugs" },
  "Drug price": { fields: ["drug_id", "amount"], method: "POST", path: () => "/api/setup/drug-price", show: () => "/api/rx/drugs" },
  "New lab test": { fields: ["name", "amount"], method: "POST", path: () => "/api/setup/tests", show: () => "/api/lab/tests" },
  "Test price": { fields: ["test_id", "amount"], method: "POST", path: () => "/api/setup/test-price", show: () => "/api/lab/tests" },
  "New bed": { fields: ["ward", "label", "amount"], method: "POST", path: () => "/api/setup/beds", show: () => "/api/beds" },
  "Bed price": { fields: ["bed_id", "amount"], method: "POST", path: () => "/api/setup/bed-price", show: () => "/api/beds" },
  "New insurer": { fields: ["name"], method: "POST", path: () => "/api/setup/insurers", show: () => "/api/payers" },
  "Consultation fee": { fields: ["amount"], method: "POST", path: () => "/api/setup/fee" },
  "Bill credit": { fields: ["visit_id", "amount", "reason"], method: "POST", path: () => "/api/credits", show: () => "/api/visits" },
  "Report": { fields: ["from", "to"], path: () => "", show: v => `/api/report/range?from=${v.from}&to=${v.to}` },
  "Export record": { fields: ["patient_id"], path: () => "", download: v => `/api/patients/${v.patient_id}/export` },
  "Pharmacy": { fields: ["prescription_id"], method: "POST", path: v => `/api/rx/${v.prescription_id}/dispense`, show: () => "/api/rx/pending" },
  "Billing": { fields: ["visit_id", "amount", "method"], method: "POST", path: v => `/api/bill/${v.visit_id}/pay`, show: v => v.visit_id ? `/api/bill/${v.visit_id}` : "/api/visits" },
};

const $ = <T extends Element>(s: string) => document.querySelector<T>(s)!;
const el = (tag: string, text = "") => Object.assign(document.createElement(tag), { textContent: text });
const say = (m: string) => { $("p").textContent = m; };

let session = "";

async function call(path: string, method = "GET", body?: Row) {
  const r = await fetch(path, { method, body: body && JSON.stringify(body),
    headers: { "Content-Type": "application/json", Authorization: `Bearer ${session}` } });
  if (!r.ok) throw new Error(await r.text());
  return r.json();
}

function show(key: string, value: unknown) {
  if (value == null) return "";
  if (key.endsWith("cents")) return (Number(value) / 100).toLocaleString("en-KE", { minimumFractionDigits: 2 });
  const s = String(value);
  return /^\d{4}-\d\d-\d\dT.*(Z|[+-]\d\d:\d\d)$/.test(s) ? new Date(s).toLocaleString("en-GB", { timeZone: "Africa/Nairobi" }) : s.replace(/^(\d{4}-\d\d-\d\d)T/, "$1 ");
}

// Which screens each role sees. The server still checks every request.
const menu: Record<string, string[]> = {
  reception: ["Register", "Correct patient", "Start visit", "Appointments", "Consent", "My password", "Set up two-step", "Confirm two-step"],
  clinician: ["Triage", "Order test", "Lab results", "History", "Consult", "Admit", "Discharge", "Add prescription", "Nursing note", "Transfer bed", "Consent", "My password", "Set up two-step", "Confirm two-step"],
  lab: ["Lab results", "My password", "Set up two-step", "Confirm two-step"],
  pharmacist: ["Pharmacy", "Receive stock", "My password", "Set up two-step", "Confirm two-step"],
  cashier: ["Billing", "New claim", "Submit claim", "Claim result", "My password", "Set up two-step", "Confirm two-step"],
  admin: Object.keys(screens),
};

// Set while the account must turn on two-step sign-in before doing anything else.
let pendingRole = "";

function start(role: string, setup = false) {
  pendingRole = setup ? role : "";
  const names = setup ? ["Set up two-step", "Confirm two-step", "My password"] : menu[role];
  $("nav").replaceChildren(...names.map(name => Object.assign(el("button", name), { onclick: () => open(name) })));
  open(names[0]);
}

async function table(path: string) {
  const rows: Row[] = await call(path);
  const t = el("table");
  if (rows.length) {
    const keys = Object.keys(rows[0]);
    for (const [i, row] of [null, ...rows].entries()) {
      const tr = el("tr");
      for (const k of keys) tr.append(el(i ? "td" : "th", i ? show(k, row![k]) : k.replace(/_?cents$/, " KSh").replaceAll("_", " ").trim() || "KSh"));
      t.append(tr);
    }
  }
  $(".t").replaceChildren(rows.length ? t : el("p", "No records yet."));
}

type Source = { path: string; label: (r: Row) => string; key?: string; keep?: (r: Row, screen: string) => boolean };

// Which visits make sense on each screen. The server enforces the same rules.
const visitStatus: Record<string, string[]> = { "Triage": ["waiting"], "Consult": ["waiting", "triaged"], "Admit": ["consulted"], "Add prescription": ["consulted"], "New claim": ["consulted"] };

const sources: Record<string, Source> = {
  patient_id: { path: "/api/patients", label: r => `${r.name} · ${r.phone || "no phone"} · born ${r.dob || "?"} · #${r.id}` },
  visit_id: { path: "/api/visits", label: r => `${r.name} · visit ${r.id} · ${r.date} · ${r.status}${Number(r.due_cents) > 0 ? ` · owes KSh ${show("due_cents", r.due_cents)}` : ""}`, keep: (r, screen) => visitStatus[screen]?.includes(String(r.status)) ?? true },
  prescription_id: { path: "/api/rx/pending", label: r => `${r.patient} · ${r.name} x${r.qty} · visit ${r.visit_id}` },
  drug_id: { path: "/api/rx/drugs", label: r => `${r.name} (${r.stock} in stock)` },
  test_id: { path: "/api/lab/tests", label: r => String(r.name) },
  order_id: { path: "/api/lab", label: r => `${r.patient} · ${r.name} · visit ${r.visit_id}`, keep: r => r.result == null },
  bed_id: { path: "/api/beds", label: r => `${r.ward} ${r.label}`, keep: (r, screen) => screen === "Bed price" || r.admission_id == null },
  admission_id: { path: "/api/beds", key: "admission_id", label: r => `${r.patient} · ${r.ward} ${r.label}`, keep: r => r.admission_id != null },
  payer_id: { path: "/api/payers", label: r => String(r.name) },
  claim_id: { path: "/api/claims", label: r => `${r.patient} · ${r.payer} · claim ${r.id} · ${r.status}`,
    keep: (r, screen) => (screen === "Claim result" ? ["submitted"] : ["draft", "rejected"]).includes(String(r.status)) },
  user_id: { path: "/api/users", label: r => `${r.username} (${r.role})` },
};

const choices: Record<string, string[]> = {
  sex: ["F", "M"], method: ["cash", "mobile", "insurance"], given: ["yes", "no"],
  role: ["reception", "clinician", "lab", "pharmacist", "cashier", "admin"],
};
const optional = ["phone", "sex", "dob", "notes", "instructions", "icd11", "note", "bp", "temp_c", "weight_kg", "drug_id", "qty", "reason"];

function option(value: string, text: string) { return Object.assign(document.createElement("option"), { value, textContent: text }); }

async function fill(select: HTMLSelectElement, field: string, screen: string, query = "") {
  const src = sources[field];
  const rows: Row[] = await call(src.path + (query ? `?q=${encodeURIComponent(query)}` : ""));
  const items = rows.filter(r => src.keep?.(r, screen) ?? true).map(r => option(String(r[src.key ?? "id"]), src.label(r)));
  const prompt = field.replace(/_id$/, "").replaceAll("_", " ");
  select.replaceChildren(option("", items.length ? `Choose ${prompt}` : `No ${prompt} to choose`), ...items);
}

function open(name: string) {
  const s = screens[name], form = el("form") as HTMLFormElement;
  const loaders: (() => Promise<void>)[] = [];
  const fail = (e: Error) => say(e.message);
  // On these two screens a blank means "leave as it is" or "show the list".
  const required = (f: string) => !["Correct patient", "History"].includes(name) ? !optional.includes(f) : f === "patient_id" && name === "Correct patient";
  for (const f of s.fields) {
    const label = f.replace(/_id$/, "").replaceAll("_", " ");
    if (sources[f] || choices[f]) {
      const select = Object.assign(document.createElement("select"), { name: f, required: required(f), ariaLabel: label });
      if (choices[f]) select.append(option("", `Choose ${label}`), ...choices[f].map(c => option(c, c)));
      else loaders.push(() => fill(select, f, name));
      if (f === "patient_id" || f === "visit_id") {
        let timer = 0;
        form.append(Object.assign(document.createElement("input"), { placeholder: "Search patient name or phone", oninput: (e: Event) => {
          clearTimeout(timer);
          const q = (e.target as HTMLInputElement).value;
          timer = window.setTimeout(() => fill(select, f, name, q).catch(fail), 300);
        } }));
      }
      if (name === "History") select.onchange = () => refresh();
      form.append(select);
    } else {
      form.append(Object.assign(document.createElement("input"), { name: f, placeholder: label, required: required(f), type: f.endsWith("password") ? "password" : ["dob", "from", "to"].includes(f) ? "date" : f === "at" ? "datetime-local" : numeric.includes(f) ? "number" : "text", step: "any" }));
    }
  }
  if (s.method || s.download) form.append(el("button", s.download ? "Download" : "Save"));
  if (s.show) form.append(Object.assign(el("button", "Show records"), { type: "button", onclick: () => refresh() }));
  const values = (): Row => Object.fromEntries([...new FormData(form)].filter(([, v]) => v !== "").map(([k, v]) => k === "amount" ? ["cents", Math.round(Number(v) * 100)] : [k, numeric.includes(k) ? Number(v) : v]));
  const load = () => Promise.all(loaders.map(l => l())).catch(fail);
  const refresh = (v = values()) => s.show && table(s.show(v)).catch(fail);
  form.onsubmit = async e => {
    e.preventDefault();
    const sent = values();
    const save = form.querySelector<HTMLButtonElement>("button:not([type=button])")!;
    save.disabled = true; // stops a double click saving twice
    try {
      if (s.download) {
        const record = JSON.stringify(await call(s.download(sent)), null, 2);
        const url = URL.createObjectURL(new Blob([record], { type: "application/json" }));
        Object.assign(document.createElement("a"), { href: url, download: `patient-${sent.patient_id}.json` }).click();
        URL.revokeObjectURL(url);
        say("Downloaded. It holds patient data, so delete the copy when done.");
        return;
      }
      const res = await call(s.path(sent), s.method, sent);
      if (name === "Confirm two-step" && pendingRole) {
        start(pendingRole);
        say("Two-step sign-in is on.");
        return;
      }
      say(s.result ? s.result(res) : "Saved.");
      form.reset(); // so the last patient is not reused by accident
      await refresh(sent);
      await load();
    } catch (err) { say((err as Error).message); }
    finally { save.disabled = false; }
  };
  $("main").replaceChildren(el("h2", name), form);
  $(".t").replaceChildren(); say("");
  load();
  document.querySelectorAll("nav button").forEach(b => b.setAttribute("aria-current", String(b.textContent === name)));
}

// Reload afterwards so no patient data stays on a shared screen.
$<HTMLButtonElement>("#logout").onclick = async () => {
  try { await call("/api/logout", "POST"); } finally { location.reload(); }
};

$<HTMLFormElement>("#login").onsubmit = async e => {
  e.preventDefault();
  const form = e.target as HTMLFormElement;
  try {
    session = "";
    $("nav").replaceChildren();
    $("main").replaceChildren();
    $(".t").replaceChildren();
    say("Signing in…");
    const user = await call("/api/login", "POST", Object.fromEntries(new FormData(form)));
    session = user.token;
    form.reset();
    start(user.role, user.setup);
    say(user.setup ? "Set up two-step sign-in to continue." : "Signed in.");
  } catch (err) { say((err as Error).message); }
};
export {};
