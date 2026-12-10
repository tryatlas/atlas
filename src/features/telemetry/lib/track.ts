// The interface's usage events, sent through Rust (`telemetry_track` in
// `src-tauri/src/commands/telemetry.rs`). Rust owns the consent gate and checks
// every event against `src-tauri/telemetry-events.toml`; the types here are
// generated from the same file, so an event or property that isn't declared
// there does not compile. `posthog-js` stays crash-only.

import { invoke } from "@tauri-apps/api/core";

import type { UiEventName, UiEvents } from "./events.gen";

type Args<E extends UiEventName> =
  UiEvents[E] extends Record<string, never> ? [] : [properties: UiEvents[E]];

/** Fire-and-forget: a failed send is never the caller's problem. */
export function track<E extends UiEventName>(event: E, ...args: Args<E>): void {
  invoke("telemetry_track", { event, properties: args[0] ?? {} }).catch(() => {});
}
