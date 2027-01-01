import { describe, expect, it } from "vitest";
import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { readSource, staleOutputs } from "../scripts/generate-telemetry-events.mjs";
import { walk } from "./support/walk";
import { expectFloor } from "./support/floor";

/**
 * `src-tauri/telemetry-events.toml` is the one list of every event Atlas may
 * send to PostHog and every property each carries. TELEMETRY.md's catalog, the
 * Rust table `TelemetryClient` checks payloads against, and the frontend's
 * typed `track` are all generated from it. This suite is what holds the code,
 * and the registry itself, to it. It fails when:
 *
 * - **a feature measures nothing.** Every directory under `src/features/` is an
 *   event's `feature` or `also_covers`, or carries an `[[exemption]]` with a
 *   written reason. A new feature therefore lands with its event, or with a
 *   stated reason it has none.
 * - **a definition is thin.** An event says what it measures and when it is
 *   sent, and each property what it holds, in sentences long enough to be one;
 *   PostHog's own definitions are pushed from these words
 *   (`scripts/sync-telemetry-definitions.mjs`).
 * - **code and registry disagree.** Every event a Rust capture call or a
 *   frontend `track` names is registered under the right sender, and every
 *   registered event is still named somewhere in the code that sends it.
 *   (`$`-prefixed events are PostHog's own; the registry describes them but
 *   the SDKs name them.)
 * - **a retired event comes back.** `[[retired]]` names are hidden in PostHog,
 *   so reusing one would send data nobody sees.
 * - **a generated file is stale**: run `bun run telemetry:gen`.
 *
 * Properties are held at runtime rather than here: `TelemetryClient` drops any
 * property the registry does not declare, or of the wrong type, and debug
 * builds assert (`src-tauri/src/telemetry/registry.rs`). A frontend event's
 * properties are typed from the registry, so `tsc` refuses an undeclared one.
 */

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const RUST_SRC = path.join(REPO_ROOT, "src-tauri", "src");
const FRONTEND_SRC = path.join(REPO_ROOT, "src");
const FEATURES = path.join(FRONTEND_SRC, "features");

/** `client.capture("x", …)`, `capture_user_initiated("x", …)`, tips'
 *  `capture(app, "x", …)`, and `telemetry::track(&app, "x", …)` / `track_ok`. */
const RUST_SEND = /\b(?:capture(?:_user_initiated)?|track(?:_ok)?)\(\s*(?:&?\w+,\s*)?"([$a-z_]+)"/g;
/** The frontend's `track("x", …)`. */
const UI_SEND = /\btrack\(\s*"([a-z_]+)"/g;

/** Rust source without its inline `#[cfg(test)] mod … { … }` blocks: test
 *  events are not sent. Each block is cut by brace depth, so production code
 *  after a test module still counts. (A `#[cfg(test)] mod x;` is not a block.) */
function productionRust(file: string): string {
  const src = readFileSync(file, "utf8");
  const start = /#\[cfg\(test\)\]\s*mod\s+\w+\s*\{/g;
  let out = "";
  let from = 0;
  for (let m = start.exec(src); m; m = start.exec(src)) {
    if (m.index < from) continue;
    out += src.slice(from, m.index);
    let depth = 0;
    let i = m.index + m[0].length - 1;
    for (; i < src.length; i++) {
      if (src[i] === "{") depth++;
      else if (src[i] === "}" && --depth === 0) break;
    }
    from = i + 1;
    start.lastIndex = from;
  }
  return out + src.slice(from);
}

const isTestFile = (file: string) => /\.test\.tsx?$/.test(file) || file.includes("/dev/");

/** At least `min` characters and a whole sentence: a definition, not a label. */
function thin(text: unknown, min: number): boolean {
  if (typeof text !== "string") return true;
  const t = text.trim();
  return t.length < min || !/[.)]$/.test(t) || /\b(TODO|TBD|FIXME|XXX)\b/.test(t);
}

describe("every feature sends events, and every event is defined", () => {
  const { events, exemptions, retired } = readSource();
  const byName = new Map(events.map((event) => [event.name, event]));
  const features = readdirSync(FEATURES, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name);

  const rust = walk(RUST_SRC, [".rs"]).map((file) => ({
    file: path.relative(REPO_ROOT, file),
    src: productionRust(file),
  }));
  const ui = walk(FRONTEND_SRC, [".ts", ".tsx"])
    .filter((file) => !isTestFile(file))
    .map((file) => ({ file: path.relative(REPO_ROOT, file), src: readFileSync(file, "utf8") }));
  const rustSends = rust.flatMap(({ file, src }) =>
    [...src.matchAll(RUST_SEND)].map((m) => ({ file, event: m[1] })),
  );
  const uiSends = ui.flatMap(({ file, src }) =>
    [...src.matchAll(UI_SEND)].map((m) => ({ file, event: m[1] })),
  );

  it("finds what it guards", () => {
    expectFloor("directories under src/features", features.length, 45);
    expectFloor("[[event]] tables in telemetry-events.toml", events.length, 60);
    expectFloor("Rust files under src-tauri/src", rust.length, 170);
    expectFloor("Rust capture/track calls naming a literal event", rustSends.length, 45);
    expectFloor("frontend track() calls", uiSends.length, 15);
  });

  it("every feature is measured by an event, or exempt with a reason", () => {
    const covered = new Set(events.flatMap((event) => [event.feature, ...event.also_covers]));
    const exempt = new Set(exemptions.map((exemption) => exemption.feature));
    const unmeasured = features.filter((f) => !covered.has(f) && !exempt.has(f));
    expect(
      unmeasured,
      "Give each of these features an event in src-tauri/telemetry-events.toml " +
        '(`feature = "…"`, or `also_covers` on the event that already measures it), ' +
        "or an [[exemption]] saying why it has none. Then `bun run telemetry:gen`.",
    ).toEqual([]);
    const both = features.filter((f) => covered.has(f) && exempt.has(f));
    expect(both, "Measured and exempt at once: drop the exemption.").toEqual([]);
  });

  it("names only features that exist", () => {
    const named = [
      ...events.flatMap((event) => [event.feature, ...event.also_covers]),
      ...exemptions.map((exemption) => exemption.feature),
    ];
    const missing = [...new Set(named)].filter((f) => !features.includes(f));
    expect(missing, "No src/features/<name> directory: rename or remove.").toEqual([]);
  });

  it("defines every event, property and exemption in real sentences", () => {
    const problems: string[] = [];
    for (const event of events) {
      if (thin(event.description, 30)) {
        problems.push(
          `${event.name}: \`description\` says what it measures (30+ chars, a sentence)`,
        );
      }
      if (thin(event.when, 12)) {
        problems.push(`${event.name}: \`when\` says the moment it is sent (a sentence)`);
      }
      for (const p of event.properties) {
        if (thin(p.description, 15)) {
          problems.push(`${event.name}.${p.name}: \`description\` says what it holds (a sentence)`);
        }
      }
    }
    for (const exemption of exemptions) {
      if (thin(exemption.reason, 30)) {
        problems.push(`exemption ${exemption.feature}: \`reason\` argues it (30+ chars)`);
      }
    }
    expect(problems).toEqual([]);
  });

  it("every event the Rust side sends is registered as a Rust event", () => {
    const wrong = rustSends
      .filter(({ event }) => byName.get(event)?.sender !== "rust")
      .map(
        ({ file, event }) => `${file}: ${event} (${byName.get(event)?.sender ?? "not registered"})`,
      );
    expect(
      wrong,
      'Register these in src-tauri/telemetry-events.toml with sender = "rust".',
    ).toEqual([]);
  });

  it("every event the frontend sends is registered as a UI event", () => {
    const wrong = uiSends
      .filter(({ event }) => byName.get(event)?.sender !== "ui")
      .map(
        ({ file, event }) => `${file}: ${event} (${byName.get(event)?.sender ?? "not registered"})`,
      );
    expect(wrong, 'Register these with sender = "ui".').toEqual([]);
  });

  it("every registered event is still sent", () => {
    const rustText = rust.map(({ src }) => src).join("\n");
    const uiNames = new Set(uiSends.map(({ event }) => event));
    const stale = events
      .filter((event) => !event.name.startsWith("$"))
      .filter((event) =>
        event.sender === "rust"
          ? // Also covers a name picked at runtime (the skills toggle, a tip's
            // outcome, the org lifecycle allowlist): it is still a literal.
            !rustText.includes(`"${event.name}"`)
          : event.sender === "ui"
            ? !uiNames.has(event.name)
            : false,
      )
      .map((event) => `${event.name} (${event.sender})`);
    expect(
      stale,
      "Nothing sends these any more: remove them from telemetry-events.toml " +
        "(the sync script hides them in PostHog).",
    ).toEqual([]);
  });

  it("a retired event is not sent again", () => {
    const sent = new Set([...rustSends, ...uiSends].map(({ event }) => event));
    const revived = retired.filter((entry) => sent.has(entry.name)).map((entry) => entry.name);
    expect(
      revived,
      "These are [[retired]], and the sync script hides them in PostHog: give the new " +
        "event its own name, or move the entry back to [[event]].",
    ).toEqual([]);
    const unargued = retired.filter((entry) => thin(entry.reason, 20)).map((entry) => entry.name);
    expect(unargued, "Say what replaced each, or why it went.").toEqual([]);
  });

  it("generated outputs are current", () => {
    const stale = staleOutputs().map((entry) => entry.path);
    expect(stale, "Run `bun run telemetry:gen`.").toEqual([]);
  });
});
