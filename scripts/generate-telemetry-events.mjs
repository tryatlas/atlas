#!/usr/bin/env node
/**
 * Generates every derived copy of the telemetry registry from the one
 * hand-edited source, `src-tauri/telemetry-events.toml`.
 *
 *   node scripts/generate-telemetry-events.mjs           rewrite the generated files
 *   node scripts/generate-telemetry-events.mjs --check    fail if any is stale
 *
 * Outputs:
 *   src-tauri/src/telemetry/events.gen.rs       EVENTS, `include!`d by
 *                                               `telemetry/registry.rs`: what
 *                                               `TelemetryClient` lets leave
 *   src/features/telemetry/lib/events.gen.ts    UiEvents: the events the frontend
 *                                               may send, and their properties
 *   TELEMETRY.md                                the generated catalog block only
 *
 * The registry's format is documented in its own header. `readSource` refuses
 * a malformed registry with every problem listed; whether the definitions are
 * any *good*, and whether the code agrees with them, is
 * `tests/telemetry-registry.test.ts`'s job.
 */

import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { formatTs, parseRegistryToml } from "./generate-settings.mjs";

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
export const SOURCE_REL = "src-tauri/telemetry-events.toml";
const COMMAND = "bun run telemetry:gen";
const GENERATED_NOTE = `Generated from ${SOURCE_REL} — do not edit. Run \`${COMMAND}\` after editing that file.`;

export const OUTPUTS = {
  rust: "src-tauri/src/telemetry/events.gen.rs",
  ts: "src/features/telemetry/lib/events.gen.ts",
  docs: "TELEMETRY.md",
};

const DOCS_BEGIN = "<!-- generated:telemetry-events -->";
const DOCS_END = "<!-- /generated:telemetry-events -->";

export const SENDERS = ["rust", "ui", "posthog-js"];
export const TYPES = [
  "string",
  "boolean",
  "integer",
  "number",
  "string-list",
  "count-map",
  "object",
];
const NAME = /^\$?[a-z][a-z0-9_]*$/;
const FEATURE = /^[a-z][a-z0-9-]*$/;

// ─── Reading and validating the source ───────────────────────────────────────

export function readSource(text = readFileSync(path.join(REPO_ROOT, SOURCE_REL), "utf8")) {
  const parsed = parseRegistryToml(text, SOURCE_REL);
  const events = parsed.event ?? [];
  const properties = parsed.property ?? [];
  const exemptions = parsed.exemption ?? [];
  const retired = parsed.retired ?? [];
  const problems = [];
  const unknownTables = Object.keys(parsed).filter(
    (table) => !["event", "property", "exemption", "retired"].includes(table),
  );
  for (const table of unknownTables) problems.push(`unknown table [[${table}]]`);

  const byName = new Map();
  for (const event of events) {
    const at = `event \`${event.name ?? "?"}\``;
    for (const field of ["name", "feature", "sender", "when", "description"]) {
      if (typeof event[field] !== "string") problems.push(`${at}: missing \`${field}\``);
    }
    for (const field of Object.keys(event)) {
      if (
        !["name", "feature", "also_covers", "sender", "when", "description", "notes"].includes(
          field,
        )
      ) {
        problems.push(`${at}: unknown field \`${field}\``);
      }
    }
    if (typeof event.name === "string" && !NAME.test(event.name)) {
      problems.push(`${at}: names are snake_case`);
    }
    if (byName.has(event.name)) problems.push(`${at}: defined twice`);
    if (event.sender !== undefined && !SENDERS.includes(event.sender)) {
      problems.push(`${at}: sender must be one of ${SENDERS.join(", ")}`);
    }
    for (const feature of [event.feature, ...(event.also_covers ?? [])]) {
      if (typeof feature === "string" && !FEATURE.test(feature)) {
        problems.push(`${at}: \`${feature}\` is not a feature directory name`);
      }
    }
    if (event.also_covers !== undefined && !Array.isArray(event.also_covers)) {
      problems.push(`${at}: also_covers is a list`);
    }
    byName.set(event.name, { ...event, also_covers: event.also_covers ?? [], properties: [] });
  }

  for (const property of properties) {
    const at = `property \`${property.event ?? "?"}.${property.name ?? "?"}\``;
    for (const field of ["event", "name", "type", "description"]) {
      if (typeof property[field] !== "string") problems.push(`${at}: missing \`${field}\``);
    }
    for (const field of Object.keys(property)) {
      if (!["event", "name", "type", "values", "optional", "description"].includes(field)) {
        problems.push(`${at}: unknown field \`${field}\``);
      }
    }
    if (typeof property.name === "string" && !NAME.test(property.name)) {
      problems.push(`${at}: names are snake_case`);
    }
    if (!TYPES.includes(property.type)) {
      problems.push(`${at}: type must be one of ${TYPES.join(", ")}`);
    }
    if (property.values !== undefined) {
      if (!Array.isArray(property.values) || property.values.length === 0) {
        problems.push(`${at}: values is a non-empty list`);
      } else if (!["string", "string-list"].includes(property.type)) {
        problems.push(`${at}: values only constrain a string or string-list`);
      }
    }
    if (property.optional !== undefined && typeof property.optional !== "boolean") {
      problems.push(`${at}: optional is true or false`);
    }
    const event = byName.get(property.event);
    if (!event) {
      problems.push(`${at}: no [[event]] named \`${property.event}\``);
      continue;
    }
    if (event.properties.some((existing) => existing.name === property.name)) {
      problems.push(`${at}: defined twice`);
    }
    event.properties.push({
      ...property,
      values: property.values ?? [],
      optional: !!property.optional,
    });
  }

  const exempt = new Set();
  for (const exemption of exemptions) {
    const at = `exemption \`${exemption.feature ?? "?"}\``;
    if (typeof exemption.feature !== "string") problems.push(`${at}: missing \`feature\``);
    if (typeof exemption.reason !== "string") problems.push(`${at}: missing \`reason\``);
    if (exempt.has(exemption.feature)) problems.push(`${at}: listed twice`);
    exempt.add(exemption.feature);
  }

  for (const entry of retired) {
    const at = `retired \`${entry.name ?? "?"}\``;
    if (typeof entry.name !== "string") problems.push(`${at}: missing \`name\``);
    if (typeof entry.reason !== "string") problems.push(`${at}: missing \`reason\``);
    if (byName.has(entry.name)) problems.push(`${at}: still an [[event]]`);
  }

  if (problems.length > 0) {
    throw new Error(`${SOURCE_REL} is malformed:\n  ${problems.join("\n  ")}`);
  }
  return { events: [...byName.values()], exemptions, retired };
}

// ─── Rust ────────────────────────────────────────────────────────────────────

const rustString = (text) => JSON.stringify(text);
const RUST_SENDER = { rust: "Rust", ui: "Ui", "posthog-js": "PosthogJs" };
const RUST_TYPE = {
  string: "String",
  boolean: "Boolean",
  integer: "Integer",
  number: "Number",
  "string-list": "StringList",
  "count-map": "CountMap",
  object: "Object",
};

function renderRust({ events }) {
  const property = (p) =>
    [
      "            PropertyDef {",
      `                name: ${rustString(p.name)},`,
      `                ty: PropertyType::${RUST_TYPE[p.type]},`,
      `                values: &[${p.values.map(rustString).join(", ")}],`,
      `                optional: ${p.optional},`,
      "            },",
    ].join("\n");
  const event = (e) =>
    [
      "    EventDef {",
      `        name: ${rustString(e.name)},`,
      `        sender: Sender::${RUST_SENDER[e.sender]},`,
      e.properties.length === 0
        ? "        properties: &[],"
        : `        properties: &[\n${e.properties.map(property).join("\n")}\n        ],`,
      "    },",
    ].join("\n");
  return `// ${GENERATED_NOTE}
//
// Every event Atlas may send, and the properties each may carry. \`include!\`d
// by \`telemetry/registry.rs\`, which defines the types.

// Laid out by the generator, not rustfmt, so a formatter pass (the
// pre-commit hook's) never makes the file disagree with its source.
#[rustfmt::skip]
pub(crate) static EVENTS: &[EventDef] = &[
${events.map(event).join("\n")}
];
`;
}

// ─── TypeScript ──────────────────────────────────────────────────────────────

function tsType(p) {
  const union = p.values.map((value) => JSON.stringify(value)).join(" | ");
  switch (p.type) {
    case "string":
      return union || "string";
    case "string-list":
      return `readonly (${union || "string"})[]`;
    case "boolean":
      return "boolean";
    case "integer":
    case "number":
      return "number";
    case "count-map":
      return "Readonly<Record<string, number>>";
    case "object":
      return "Readonly<Record<string, unknown>>";
  }
  throw new Error(`no TS type for ${p.type}`);
}

const jsDoc = (text, indent) =>
  `${indent}/** ${text.replaceAll("*/", "*\\/").replaceAll("\n", " ")} */`;

function renderTs({ events }) {
  const ui = events.filter((event) => event.sender === "ui");
  const body = ui
    .map((event) => {
      const props =
        event.properties.length === 0
          ? "Record<string, never>"
          : `{\n${event.properties
              .map(
                (p) =>
                  `${jsDoc(p.description, "    ")}\n    ${p.name}${p.optional ? "?" : ""}: ${tsType(p)};`,
              )
              .join("\n")}\n  }`;
      return `${jsDoc(`${event.description} Sent when: ${event.when}`, "  ")}\n  ${event.name}: ${props};`;
    })
    .join("\n");
  return `// ${GENERATED_NOTE}

/**
 * The events the frontend may send, through \`track\` in \`./track\`, and the
 * properties each carries. Rust checks every one against the same registry
 * before it leaves; anything not declared there is dropped.
 */
export interface UiEvents {
${body}
}

export type UiEventName = keyof UiEvents;
`;
}

// ─── TELEMETRY.md ────────────────────────────────────────────────────────────

const SENDER_LABEL = { rust: "Rust", ui: "UI, through Rust", "posthog-js": "posthog-js" };
const cell = (text) => text.replaceAll("|", "\\|").replaceAll("\n", " ");

function docsType(p) {
  const values = p.values.map((v) => `\`${v}\``).join(" / ");
  const base = p.type === "string-list" && values ? `list of ${values}` : values || p.type;
  return p.optional ? `${base}, optional` : base;
}

function docsEvent(event) {
  const lines = [
    `#### \`${event.name}\``,
    "",
    `${event.description} **Sent when:** ${event.when} **By:** ${SENDER_LABEL[event.sender]}.`,
  ];
  if (event.properties.length === 0) {
    lines.push("", "No properties beyond the common ones.");
  } else {
    lines.push("", "| Property | Type | What it holds |", "| --- | --- | --- |");
    for (const p of event.properties) {
      lines.push(`| \`${p.name}\` | ${cell(docsType(p))} | ${cell(p.description)} |`);
    }
  }
  if (event.notes) lines.push("", event.notes.replaceAll("\n", " "));
  return lines.join("\n");
}

function renderDocsBlock({ events }) {
  const features = [];
  for (const event of events) {
    let group = features.find((f) => f.name === event.feature);
    if (!group) features.push((group = { name: event.feature, events: [] }));
    group.events.push(event);
  }
  const sections = features.map((feature) => {
    const covers = [...new Set(feature.events.flatMap((e) => e.also_covers))];
    const lines = [`### ${feature.name}`];
    if (covers.length) {
      lines.push("", `Also the measure of ${covers.map((c) => `\`${c}\``).join(", ")}.`);
    }
    for (const event of feature.events) lines.push("", docsEvent(event));
    return lines.join("\n");
  });
  return `${DOCS_BEGIN}

<!-- ${GENERATED_NOTE} -->

${sections.join("\n\n")}

${DOCS_END}`;
}

function spliceDocs(current, block) {
  const begin = current.indexOf(DOCS_BEGIN);
  const end = current.indexOf(DOCS_END);
  if (begin === -1 || end === -1 || end < begin) {
    throw new Error(`${OUTPUTS.docs} has no ${DOCS_BEGIN} … ${DOCS_END} block`);
  }
  return current.slice(0, begin) + block + current.slice(end + DOCS_END.length);
}

// ─── Driver ──────────────────────────────────────────────────────────────────

/** Every output's expected content, keyed by repo-relative path. */
export function renderAll(source = readSource()) {
  const read = (relative) => readFileSync(path.join(REPO_ROOT, relative), "utf8");
  return [
    { path: OUTPUTS.rust, content: renderRust(source) },
    { path: OUTPUTS.ts, content: formatTs(renderTs(source), OUTPUTS.ts) },
    {
      path: OUTPUTS.docs,
      content: formatTs(spliceDocs(read(OUTPUTS.docs), renderDocsBlock(source)), OUTPUTS.docs),
    },
  ];
}

export function staleOutputs(source = readSource()) {
  return renderAll(source).filter((entry) => {
    try {
      return readFileSync(path.join(REPO_ROOT, entry.path), "utf8") !== entry.content;
    } catch {
      return true;
    }
  });
}

function main() {
  if (process.argv.includes("--check")) {
    const stale = staleOutputs();
    if (stale.length > 0) {
      console.error(
        `Stale telemetry outputs (run \`${COMMAND}\`):\n  ${stale.map((e) => e.path).join("\n  ")}`,
      );
      process.exit(1);
    }
    return;
  }
  for (const entry of renderAll()) writeFileSync(path.join(REPO_ROOT, entry.path), entry.content);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main();
}
