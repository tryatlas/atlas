#!/usr/bin/env node
/**
 * Push `src-tauri/telemetry-events.toml`'s definitions to PostHog, so the
 * event and property lists there say what the registry says.
 *
 *   node scripts/sync-telemetry-definitions.mjs           show what would change
 *   node scripts/sync-telemetry-definitions.mjs --apply   change it
 *
 * Needs a personal API key with the `event_definition:write` and
 * `property_definition:write` scopes:
 *
 *   POSTHOG_PERSONAL_API_KEY   required
 *   POSTHOG_PROJECT_ID         default 432811 (the "Atlas" project)
 *   POSTHOG_API_HOST           default https://us.posthog.com
 *
 * For each registered event PostHog already knows (it creates a definition on
 * first ingestion, so an event not yet sent is skipped and listed): the
 * description ("<what it measures> Sent when: <when>"), the tags `desktop` and
 * its feature, and verified. For each property: its description, prefixed with
 * the desktop events it describes (a property name is one definition in
 * PostHog, shared with the web app's and the server's events), and its type.
 * Each `[[retired]]` event is hidden. Nothing else is touched: the project is
 * shared with the web app and the server, whose events this file does not
 * describe.
 *
 * Run by hand, or on release. CI never runs it: it is the one telemetry step
 * that needs the network.
 */

import { readSource } from "./generate-telemetry-events.mjs";

const apply = process.argv.includes("--apply");
const key = process.env.POSTHOG_PERSONAL_API_KEY;
const project = process.env.POSTHOG_PROJECT_ID ?? "432811";
const host = (process.env.POSTHOG_API_HOST ?? "https://us.posthog.com").replace(/\/$/, "");

if (!key) {
  console.error("Set POSTHOG_PERSONAL_API_KEY (a personal API key, not the project key).");
  process.exit(1);
}

const PROPERTY_TYPE = {
  string: "String",
  "string-list": "String",
  boolean: "Boolean",
  integer: "Numeric",
  number: "Numeric",
};

async function api(method, path, body) {
  const headers = { Authorization: `Bearer ${key}`, "Content-Type": "application/json" };
  const init =
    body === undefined ? { method, headers } : { method, headers, body: JSON.stringify(body) };
  const response = await fetch(`${host}/api/projects/${project}${path}`, init);
  if (!response.ok) {
    throw new Error(`${method} ${path}: ${response.status} ${await response.text()}`);
  }
  return response.json();
}

/** The definition named exactly `name`: PostHog's `search` is a substring match. */
async function find(kind, name, extra = "") {
  const query = `?search=${encodeURIComponent(name)}&limit=100${extra}`;
  const page = await api("GET", `/${kind}/${query}`);
  return page.results.find((definition) => definition.name === name) ?? null;
}

async function update(kind, definition, data, label) {
  // Tags are a set: PostHog hands them back in its own order.
  const same = (field, value) =>
    field === "tags"
      ? JSON.stringify([...(definition.tags ?? [])].sort()) === JSON.stringify([...value].sort())
      : JSON.stringify(definition[field]) === JSON.stringify(value);
  const changed = Object.entries(data).filter(([field, value]) => !same(field, value));
  if (changed.length === 0) return false;
  console.log(
    `${apply ? "update" : "would update"} ${label}: ${changed.map(([f]) => f).join(", ")}`,
  );
  if (apply) await api("PATCH", `/${kind}/${definition.id}/`, Object.fromEntries(changed));
  return true;
}

async function main() {
  const { events, retired } = readSource();
  const unseen = [];
  let changes = 0;

  for (const event of events) {
    const definition = await find("event_definitions", event.name);
    if (!definition) {
      unseen.push(event.name);
      continue;
    }
    const data = {
      description: `${event.description} Sent when: ${event.when}`,
      tags: [...new Set([...(definition.tags ?? []), "desktop", event.feature])].sort(),
      verified: true,
    };
    if (await update("event_definitions", definition, data, `event ${event.name}`)) changes++;
  }

  const properties = new Map();
  for (const event of events) {
    for (const property of event.properties) {
      const entry = properties.get(property.name) ?? { type: property.type, uses: [] };
      entry.uses.push({ event: event.name, description: property.description });
      properties.set(property.name, entry);
    }
  }
  for (const [name, { type, uses }] of properties) {
    if (name.startsWith("$")) continue; // PostHog's own; it describes them
    const definition = await find("property_definitions", name, "&type=event");
    if (!definition) continue;
    // One definition per name in a project shared with the web app and the
    // server: say which desktop events the words describe, so they never read
    // as the meaning of a same-named property someone else sends.
    const byDescription = new Map();
    for (const use of uses) {
      byDescription.set(use.description, [
        ...(byDescription.get(use.description) ?? []),
        use.event,
      ]);
    }
    const description = [...byDescription]
      .map(([text, names]) => `Atlas desktop, on ${names.join(", ")}: ${text}`)
      .join(" ");
    const data = { description };
    if (PROPERTY_TYPE[type]) data.property_type = PROPERTY_TYPE[type];
    if (await update("property_definitions", definition, data, `property ${name}`)) changes++;
  }

  const retiredMissing = [];
  for (const entry of retired) {
    const definition = await find("event_definitions", entry.name);
    if (!definition) {
      retiredMissing.push(entry.name);
      continue;
    }
    const data = { hidden: true, description: `Retired: ${entry.reason}` };
    if (await update("event_definitions", definition, data, `retired ${entry.name}`)) changes++;
  }

  console.log(`\n${changes} definition(s) ${apply ? "updated" : "to update (pass --apply)"}.`);
  if (retiredMissing.length > 0) {
    console.log(`Retired but not found in PostHog, so not hidden: ${retiredMissing.join(", ")}`);
  }
  if (unseen.length > 0) {
    console.log(`Not yet seen by PostHog, so skipped: ${unseen.join(", ")}`);
  }
}

main().catch((error) => {
  console.error(error.message);
  process.exit(1);
});
