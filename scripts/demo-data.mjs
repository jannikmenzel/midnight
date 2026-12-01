import { DatabaseSync } from "node:sqlite";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const out = process.argv[2];
if (!out) {
  console.error("usage: node scripts/demo-data.mjs <path/to/midnight.db>");
  process.exit(1);
}

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const TODAY = "2026-10-30";
const NOTE = "Thank you for your business.";

const cents = (euros) => Math.round(euros * 100);
const vatOf = (net) => Math.floor((net * 19 + 50) / 100);
const iso = (d) => d.toISOString().slice(0, 10);
const addDays = (date, n) => iso(new Date(Date.parse(date) + n * 86400000));
const workdays = (from, to) => {
  const list = [];
  for (let d = from; d <= to; d = addDays(d, 1)) {
    const wd = new Date(`${d}T12:00:00Z`).getUTCDay();
    if (wd !== 0 && wd !== 6) list.push(d);
  }
  return list;
};
const SHIFT = Math.max(0, Math.floor((Date.parse(iso(new Date())) - Date.parse(TODAY)) / (7 * 86400000)) * 7);
const at = (date) => (date ? addDays(date, SHIFT) : date);
const ddmm = (d, m, y) => {
  const [yy, mm, dd] = at(`20${y}-${m}-${d}`).split("-");
  return [dd, mm, yy.slice(2)];
};
const shiftSpans = (text) =>
  text.replace(/(\d{2})\/(\d{2})–(\d{2})\/(\d{2})\/(\d{2})/, (_, d1, m1, d2, m2, y) => {
    const [a, b] = [ddmm(d1, m1, y), ddmm(d2, m2, y)];
    return `${a[0]}/${a[1]}–${b.join("/")}`;
  });

for (const suffix of ["", "-wal", "-shm"]) if (existsSync(out + suffix)) rmSync(out + suffix);
mkdirSync(dirname(out), { recursive: true });
const db = new DatabaseSync(out);
const migrations = readdirSync(join(root, "src-tauri/migrations"))
  .filter((f) => f.endsWith(".sql"))
  .sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
for (const file of migrations) db.exec(readFileSync(join(root, "src-tauri/migrations", file), "utf8"));
db.exec(`PRAGMA user_version = ${migrations.length}`);

const settings = {
  onboarded: true,
  company_name: "Lena Vogt Design",
  company_owner: "Lena Vogt",
  company_email: "hello@lenavogt.example",
  company_phone: "+49 30 1234567",
  company_address_line1: "Kastanienallee 12",
  company_zip: "10435",
  company_city: "Berlin",
  company_country: "DE",
  company_vat_id: "DE123456789",
  company_tax_number: "13/345/67890",
  company_iban: "DE89370400440532013000",
  company_bic: "COBADEFFXXX",
  company_bank_name: "Commerzbank",
  company_website: "lenavogt.example",
  language: "en",
  locale: "en-GB",
  date_format: "dd/MM/yyyy",
  invoice_note: NOTE,
  check_updates: false,
  weekly_hours_limit: 40,
};
db.prepare("INSERT INTO settings (key, value) VALUES ('app', ?)").run(JSON.stringify(settings));

const customers = {
  nordlicht: { name: "Nordlicht Verlag GmbH", contact: "Jonas Berg", line1: "Hafenstraße 21", zip: "20457", city: "Hamburg", vat: "DE298765431", number: "K-1001" },
  fjordwerk: { name: "Fjordwerk Software GmbH", contact: "Mira Hansen", line1: "Holtenauer Straße 88", zip: "24105", city: "Kiel", vat: "DE312456789", number: "K-1002" },
  sandkorn: { name: "Rösterei Sandkorn", contact: "Paul Winter", line1: "Karl-Liebknecht-Straße 54", zip: "04275", city: "Leipzig", vat: null, number: "K-1003" },
  bergwind: { name: "Bergwind Outdoor e.K.", contact: "Anna Stadler", line1: "Bahnhofstraße 7", zip: "82467", city: "Garmisch-Partenkirchen", vat: "DE276543210", number: "K-1004" },
  weissgrund: { name: "Atelier Weissgrund", contact: "Clara Weiss", line1: "Lindenstraße 3", zip: "14467", city: "Potsdam", vat: null, number: "K-1005" },
};
const customer = db.prepare(
  `INSERT INTO customers (id, name, contact, email, address_line1, zip, city, country, vat_number, default_payment_terms, customer_number, created_at)
   VALUES (?, ?, ?, ?, ?, ?, ?, 'DE', ?, 14, ?, '2025-01-10T09:00:00Z')`,
);
for (const [id, c] of Object.entries(customers)) {
  const email = `${c.contact.split(" ")[0].toLowerCase()}@${id}.example`;
  customer.run(id, c.name, c.contact, email, c.line1, c.zip, c.city, c.vat, c.number);
}
const details = (c) => [c.name, c.contact, c.line1, `${c.zip} ${c.city}`, ...(c.vat ? [`USt-IdNr.: ${c.vat}`] : [])].join("\n");

const project = db.prepare(
  `INSERT INTO tracker_projects (id, name, customer_id, rate_cents, estimate_hours, fixed_price_cents, start_date, end_date, created_at)
   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
);
const addProject = (id, name, customerId, rate, estimate, fixed, start, end) =>
  project.run(id, name, customerId, rate, estimate, fixed, at(start), at(end), `${at(start)}T08:00:00Z`);
addProject("relaunch", "Website relaunch", "nordlicht", cents(95), 160, null, "2026-08-03", "2026-11-27");
addProject("shop", "Online shop", "sandkorn", cents(85), 80, null, "2026-08-03", "2026-11-30");
addProject("design", "Design system", "fjordwerk", cents(105), 120, null, "2026-08-03", "2026-12-18");
addProject("brand", "Brand identity", "weissgrund", null, 50, cents(4800), "2026-09-01", "2026-11-13");
addProject("maintenance", "Maintenance", "bergwind", cents(80), null, null, "2026-08-03", "2026-12-31");

const invoiceRow = db.prepare(
  `INSERT INTO invoices (id, invoice_number, customer_id, customer_name, customer_details, status, issue_date, due_date, line_items,
     vat_rate, subtotal_cents, vat_cents, amount_cents, note, paid_at, created_at, updated_at)
   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 19, ?, ?, ?, ?, ?, ?, ?)`,
);
const hours = (name, qty, rate) => ({ name, quantity: qty, price_cents: cents(rate), unit: "HUR" });
const flat = (name, amount) => ({ name, quantity: 1, price_cents: cents(amount), unit: "LS" });
const invoice = (number, customerId, issueDate, dueDate, status, paidDate, list) => {
  const [issue, due, paidAt] = [at(issueDate), at(dueDate), at(paidDate)];
  const items = list.map((i) => ({ ...i, name: shiftSpans(i.name) }));
  const c = customers[customerId];
  const subtotal = items.reduce((s, i) => s + Math.round(i.quantity * i.price_cents), 0);
  const vat = vatOf(subtotal);
  const stamp = `${issue}T09:00:00Z`;
  invoiceRow.run(number, number, customerId, c.name, details(c), status, issue, due, JSON.stringify(items), subtotal, vat, subtotal + vat, NOTE, paidAt, stamp, stamp);
};

invoice("INV-2025-0001", "nordlicht", "2025-01-17", "2025-01-31", "paid", "2025-01-28", [hours("Magazine layout", 40, 95)]);
invoice("INV-2025-0002", "fjordwerk", "2025-02-14", "2025-02-28", "paid", "2025-02-25", [hours("App screens", 48, 105)]);
invoice("INV-2025-0003", "nordlicht", "2025-03-21", "2025-04-04", "paid", "2025-04-01", [hours("Book covers", 45, 95)]);
invoice("INV-2025-0004", "nordlicht", "2025-04-25", "2025-05-09", "paid", "2025-05-06", [hours("Catalogue spring", 31.5, 95)]);
invoice("INV-2025-0005", "fjordwerk", "2025-05-30", "2025-06-13", "paid", "2025-06-10", [hours("Onboarding flow", 45, 105)]);
invoice("INV-2025-0006", "nordlicht", "2025-06-27", "2025-07-11", "paid", "2025-07-08", [hours("Author portraits layout", 38, 95)]);
invoice("INV-2025-0007", "nordlicht", "2025-08-29", "2025-09-12", "paid", "2025-09-09", [hours("Catalogue autumn", 33.5, 95)]);
invoice("INV-2025-0008", "nordlicht", "2025-09-26", "2025-10-10", "paid", "2025-10-07", [hours("Newsletter design", 42, 95), flat("Image licences", 10.2)]);
invoice("INV-2025-0009", "bergwind", "2025-11-14", "2025-11-28", "paid", "2025-11-25", [hours("Shop maintenance", 57.5, 80)]);
invoice("INV-2025-0010", "sandkorn", "2025-12-05", "2025-12-19", "paid", "2025-12-16", [hours("Packaging labels", 53.5, 85)]);

invoice("INV-2026-0001", "fjordwerk", "2026-01-09", "2026-01-23", "paid", "2026-01-19", [hours("Design system audit", 36, 105)]);
invoice("INV-2026-0002", "nordlicht", "2026-01-23", "2026-02-06", "paid", "2026-02-03", [hours("Editorial templates", 30, 95)]);
invoice("INV-2026-0003", "bergwind", "2026-02-06", "2026-02-20", "paid", "2026-02-18", [hours("Shop maintenance Q1", 20, 80)]);
invoice("INV-2026-0004", "weissgrund", "2026-02-20", "2026-03-06", "paid", "2026-02-26", [flat("Moodboards", 900)]);
invoice("INV-2026-0005", "nordlicht", "2026-03-06", "2026-03-20", "paid", "2026-03-16", [hours("Newsletter templates", 24, 95)]);
invoice("INV-2026-0006", "fjordwerk", "2026-03-20", "2026-04-03", "paid", "2026-03-31", [hours("Component library", 27.5, 105)]);
invoice("INV-2026-0007", "sandkorn", "2026-04-03", "2026-04-17", "canceled", null, [hours("Shop audit", 8, 85)]);
invoice("INV-2026-0008", "nordlicht", "2026-04-17", "2026-05-01", "paid", "2026-04-27", [hours("Author pages", 35, 95)]);
invoice("INV-2026-0009", "bergwind", "2026-04-30", "2026-05-14", "paid", "2026-05-12", [hours("Shop maintenance Q2", 20, 80), flat("Plugin licence", 18.82)]);
invoice("INV-2026-0010", "weissgrund", "2026-05-15", "2026-05-29", "paid", "2026-05-22", [flat("Brand workshop", 1100), flat("Printing samples", 39.17)]);
invoice("INV-2026-0011", "fjordwerk", "2026-05-29", "2026-06-12", "paid", "2026-06-08", [hours("Icon set", 11, 105), flat("Test devices", 20.32)]);
invoice("INV-2026-0012", "nordlicht", "2026-06-05", "2026-06-19", "paid", "2026-06-15", [hours("Event poster", 7, 95), flat("Image licences", 41.15)]);
invoice("INV-2026-0013", "fjordwerk", "2026-06-12", "2026-06-26", "canceled", null, [hours("Workshop", 8, 105)]);
invoice("INV-2026-0014", "nordlicht", "2026-06-30", "2026-07-14", "paid", "2026-07-10", [hours("Editorial templates", 33, 95)]);
invoice("INV-2026-0015", "sandkorn", "2026-07-15", "2026-07-29", "paid", "2026-07-24", [hours("Online shop concept", 39.75, 85)]);
invoice("INV-2026-0016", "weissgrund", "2026-07-31", "2026-08-14", "paid", "2026-08-06", [flat("Logo refresh", 2422.5)]);
invoice("INV-2026-0017", "bergwind", "2026-08-14", "2026-08-28", "paid", "2026-08-25", [hours("Shop maintenance (July)", 38, 80)]);
invoice("INV-2026-0018", "fjordwerk", "2026-08-31", "2026-09-14", "paid", "2026-09-10", [hours("Design system (03/08–28/08/26)", 44.25, 105)]);
invoice("INV-2026-0019", "nordlicht", "2026-09-15", "2026-09-29", "paid", "2026-09-26", [hours("Website relaunch (17/08–11/09/26)", 41.5, 95)]);
invoice("INV-2026-0020", "sandkorn", "2026-09-30", "2026-10-14", "paid", "2026-10-09", [hours("Online shop (01/09–25/09/26)", 60, 85), hours("Product photo editing", 12, 85)]);
invoice("INV-2026-0021", "bergwind", "2026-09-28", "2026-10-12", "overdue", null, [hours("Maintenance (03/08–25/09/26)", 29.25, 80), flat("Shop migration", 2760)]);
invoice("INV-2026-0022", "fjordwerk", "2026-10-15", "2026-11-14", "unpaid", null, [hours("Design system (03/08–28/09/26)", 89.75, 105)]);
invoice("INV-2026-0023", "nordlicht", "2026-10-20", "2026-11-03", "unpaid", null, [hours("Website relaunch (03/08–16/10/26)", 86.5, 95)]);
invoice("INV-2026-0024", "weissgrund", "2026-10-30", "2026-11-13", "draft", null, [flat("Brand identity, first round", 1806.25)]);

const product = db.prepare("INSERT INTO invoice_products (id, name, price_cents, unit, usage_count) VALUES (?, ?, ?, ?, ?)");
product.run("design-hour", "Design hour", cents(95), "HUR", 14);
product.run("workshop-day", "Workshop day", cents(960), "DAY", 3);
product.run("maintenance-hour", "Maintenance hour", cents(80), "HUR", 6);

const plan = [
  ["design", "2026-08-03", "2026-08-31", 2700, "INV-2026-0022", ["Components", "Tokens", "Documentation"]],
  ["design", "2026-09-01", "2026-09-28", 2685, "INV-2026-0022", ["Components", "Review", "Documentation"]],
  ["design", "2026-10-01", "2026-10-30", 960, null, ["Dark mode", "Review"]],
  ["relaunch", "2026-08-03", "2026-08-31", 1200, "INV-2026-0023", ["Sitemap", "Wireframes"]],
  ["relaunch", "2026-09-01", "2026-09-30", 1500, "INV-2026-0023", ["Article layout", "Navigation"]],
  ["relaunch", "2026-10-01", "2026-10-16", 2490, "INV-2026-0023", ["CMS setup", "Article layout", "Page templates"]],
  ["relaunch", "2026-10-19", "2026-10-29", 660, null, ["Page templates", "Search"]],
  ["shop", "2026-09-01", "2026-09-25", 3600, "INV-2026-0020", ["Product pages", "Checkout", "Product photos"]],
  ["shop", "2026-10-01", "2026-10-30", 375, null, ["Shipping rates"]],
  ["brand", "2026-09-01", "2026-09-30", 450, "INV-2026-0024", ["Logo sketches"]],
  ["brand", "2026-10-01", "2026-10-23", 420, "INV-2026-0024", ["Typography", "Colour palette"]],
  ["brand", "2026-10-26", "2026-10-30", 405, null, ["Stationery"]],
  ["maintenance", "2026-08-03", "2026-08-31", 900, "INV-2026-0021", ["Updates", "Backups"]],
  ["maintenance", "2026-09-01", "2026-09-25", 855, "INV-2026-0021", ["Bug fixes", "Updates"]],
  ["maintenance", "2026-10-01", "2026-10-30", 195, null, ["Updates"]],
];
const entryRow = db.prepare(
  `INSERT INTO tracker_entries (id, project_id, date, start, stop, duration, description, billed, invoice_id, created_at)
   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
);
const offset = (date) => (date.slice(5) >= "10-25" || date.slice(5) < "03-29" ? "+01:00" : "+02:00");
const clock = (min) => `${String(Math.floor(min / 60)).padStart(2, "0")}:${String(min % 60).padStart(2, "0")}`;
const cursor = {};
let entrySeq = 0;
const track = (projectId, day, startMin, minutes, description, invoiceId) => {
  const date = at(day);
  const start = `${date}T${clock(startMin)}:00${offset(date)}`;
  const stop = `${date}T${clock(startMin + minutes)}:00${offset(date)}`;
  entryRow.run(`e${String(++entrySeq).padStart(4, "0")}`, projectId, date, start, stop, minutes * 60, description, invoiceId ? 1 : 0, invoiceId, start);
};
track("relaunch", "2026-10-30", 13 * 60, 195, "Page templates", null);
for (const [projectId, from, to, minutes, invoiceId, descriptions] of plan) {
  const days = workdays(from, to);
  const count = Math.min(days.length, Math.max(1, Math.round(minutes / 180)));
  const quarters = minutes / 15;
  for (let i = 0; i < count; i++) {
    const date = days[Math.floor((i * days.length) / count)];
    const length = (Math.floor(quarters / count) + (i < quarters % count ? 1 : 0)) * 15;
    let start = cursor[date] ?? 9 * 60;
    if (date === "2026-10-30" && start < 16 * 60 + 15 && start + length > 13 * 60) start = 16 * 60 + 30;
    track(projectId, date, start, length, descriptions[i % descriptions.length], invoiceId);
    cursor[date] = start + length + 15;
  }
}
const running = new Date(Date.now() - 74 * 60 * 1000).toISOString().slice(0, 19) + "Z";
db.prepare(
  "INSERT INTO tracker_entries (id, project_id, date, start, duration, description, created_at) VALUES ('running', 'relaunch', ?, ?, 0, 'Page templates', ?)",
).run(running.slice(0, 10), running, running);

const recurringRow = db.prepare(
  `INSERT INTO expense_recurring (id, name, amount_cents, category_slug, frequency, anchor_day, status, expenses_generated, next_scheduled_at, last_generated_at, created_at, deductible_percent)
   VALUES (?, ?, ?, ?, ?, ?, 'active', ?, ?, ?, '2025-01-02T09:00:00Z', 100)`,
);
const expenseRow = db.prepare(
  `INSERT INTO expenses (id, date, name, amount_cents, category_slug, expense_recurring_id, deductible_percent, created_at, updated_at)
   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
);
let expenseSeq = 0;
const expense = (day, name, amount, category, percent = 100, recurringId = null) => {
  const date = at(day);
  const stamp = `${date}T10:00:00Z`;
  expenseRow.run(`x${String(++expenseSeq).padStart(4, "0")}`, date, name, cents(amount), category, recurringId, percent, stamp, stamp);
};
const recurring = [
  ["coworking", "Coworking Mitte", 219, "workspace", 28, 1],
  ["figma", "Figma", 45, "software", 22, 1],
  ["mobile", "Mobile & internet", 44.99, "telecom", 8, 1],
  ["adobe", "Adobe Creative Cloud", 65.99, "software", 2, 1],
  ["insurance", "Professional liability insurance", 384, "insurance", 18, 12],
];
for (const [id, name, amount, category, dayOfMonth, every] of recurring) {
  const dates = [];
  let [y, m] = [2025, every === 12 ? 9 : 1];
  for (;;) {
    const date = `${y}-${String(m).padStart(2, "0")}-${String(dayOfMonth).padStart(2, "0")}`;
    if (date > TODAY) {
      recurringRow.run(id, name, cents(amount), category, every === 12 ? "annual" : "monthly_date", Number(at(date).slice(8)), dates.length, at(date), `${at(dates.at(-1))}T06:00:00Z`);
      break;
    }
    dates.push(date);
    m += every;
    while (m > 12) {
      m -= 12;
      y++;
    }
  }
  for (const date of dates) expense(date, name, amount, category, 100, id);
}

const oneOff = [
  ["2025-02-05", "Monitor", 649, "hardware"],
  ["2025-03-12", "Standing desk", 890, "office"],
  ["2025-04-09", "Camera body", 1890, "hardware"],
  ["2025-05-21", "Lens", 1190, "hardware"],
  ["2025-06-18", "Design conference", 790, "training"],
  ["2025-06-18", "Hotel for the conference", 410, "travel"],
  ["2025-07-15", "Tax advisor", 1250, "other"],
  ["2025-09-03", "Illustrator for Nordlicht", 1200, "contractors"],
  ["2025-10-08", "Business cards", 120, "marketing"],
  ["2025-11-19", "Design books", 96.4, "training"],
  ["2026-01-14", "Desk chair", 649, "office"],
  ["2026-02-11", "MacBook Pro 14", 3299, "hardware"],
  ["2026-03-19", "UX conference Berlin", 590, "training"],
  ["2026-03-19", "Hotel for the conference", 312.4, "travel"],
  ["2026-04-22", "Tax advisor", 480, "other"],
  ["2026-05-13", "Camera for product shots", 1149, "hardware"],
  ["2026-06-17", "Copywriter for Sandkorn", 850, "contractors"],
  ["2026-07-08", "Design books", 86.5, "training"],
  ["2026-09-10", "Postage and packaging", 32.66, "office"],
  ["2026-09-24", "Client lunch Sandkorn", 64.2, "meals", 70],
  ["2026-09-29", "Typeface licence", 189, "software"],
  ["2026-10-15", "Train to Hamburg", 89.4, "travel"],
];
for (const [date, name, amount, category, percent] of oneOff) expense(date, name, amount, category, percent ?? 100);

const tax = {
  activity: "Graphic and web design",
  activity_start: "2021-04-01",
  church_tax_rate: 9,
  health_status: "voluntary",
  health_cents: cents(5000),
  care_cents: cents(1400),
  sick_pay: true,
  prepayments_cents: cents(3000),
};
db.prepare("INSERT INTO tax_years (year, data, updated_at) VALUES (2026, ?, '2026-10-01T09:00:00Z')").run(JSON.stringify(tax));

db.close();
console.log(`demo database written to ${out}`);
