// Static guards for mistakes that tests have missed before. Run with
// `npm run lint:templates`; CI runs it on every push.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

const templatesDir = "templates";
const failures = [];
const fail = (file, message) => failures.push(`${file}: ${message}`);

// Forms that visitors submit without an account, protected by origin checks or
// unguessable URLs instead of a session CSRF token.
const anonymousForms = [
  "/w/{{ public_id }}/claim",
  "/w/{{ public_id }}/password",
  "/w/{{ public_id }}/claims/",
  "/account/recovery",
  "/register",
  "/login",
];

// Owner-facing pages must never be derived from claim state (AGENTS.md).
const ownerTemplates = ["wishlist_detail.html", "wishlists.html", "account.html"];
const claimStateInTemplateCode = /\{[{%][^}]*\b(available|remaining|claimed|claims?_?count|my_claims)\b[^}]*[}%]\}/;

for (const name of readdirSync(templatesDir).filter(file => file.endsWith(".html"))) {
  const source = readFileSync(join(templatesDir, name), "utf8");

  if (/\s(on[a-z]+)\s*=/i.test(source.replace(/<script[\s\S]*?<\/script>/g, ""))) {
    fail(name, "inline event handlers are blocked by the Content-Security-Policy; use a data- attribute handled in static/js");
  }
  if (/\|\s*safe\b/.test(source)) {
    fail(name, "`|safe` disables Askama escaping");
  }
  if (/<head>/.test(source) && !/name="viewport" content="width=device-width, initial-scale=1"/.test(source)) {
    fail(name, "missing the standard viewport meta tag");
  }
  if (ownerTemplates.includes(name) && claimStateInTemplateCode.test(source)) {
    fail(name, "owner-facing template references claim state");
  }

  for (const [, attributes, body] of source.matchAll(/<form\b([^>]*)>([\s\S]*?)<\/form>/g)) {
    const method = /method="(\w+)"/i.exec(attributes)?.[1]?.toLowerCase();
    if (!method) {
      fail(name, `form without an explicit method: <form${attributes}>`);
      continue;
    }
    if (method !== "post") continue;
    const action = /action="([^"]*)"/.exec(attributes)?.[1] ?? "";
    const anonymous = anonymousForms.some(prefix => action.startsWith(prefix));
    if (!anonymous && !/name="csrf"/.test(body)) {
      fail(name, `POST form to ${action || "(current page)"} has no csrf field`);
    }
  }
}

const css = readFileSync("static/css/app.css", "utf8");
if (!/\[hidden\]\s*\{\s*display:\s*none\s*!important/.test(css)) {
  failures.push("static/css/app.css: missing the global [hidden] rule (author display rules otherwise defeat the hidden attribute)");
}

if (failures.length > 0) {
  console.error(failures.map(line => `  ${line}`).join("\n"));
  console.error(`\n${failures.length} template lint failure(s).`);
  process.exit(1);
}
console.log("Template lint passed.");
