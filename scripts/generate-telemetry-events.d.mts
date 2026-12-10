/**
 * Types for `generate-telemetry-events.mjs`, which is plain Node ESM so it can
 * run with no build step. Only the surface the tests and the PostHog sync
 * script use is declared.
 */

export type Sender = "rust" | "ui" | "posthog-js";

/** One `[[property]]` entry of `src-tauri/telemetry-events.toml`, attached to its event. */
export interface PropertySource {
  event: string;
  name: string;
  type: string;
  values: string[];
  optional: boolean;
  description: string;
}

/** One `[[event]]` entry, with its properties gathered. */
export interface EventSource {
  name: string;
  feature: string;
  also_covers: string[];
  sender: Sender;
  when: string;
  description: string;
  notes?: string;
  properties: PropertySource[];
}

/** One `[[exemption]]` entry. */
export interface ExemptionSource {
  feature: string;
  reason: string;
}

/** One `[[retired]]` entry: an event Atlas no longer sends. */
export interface RetiredSource {
  name: string;
  reason: string;
}

export interface TelemetrySource {
  events: EventSource[];
  exemptions: ExemptionSource[];
  retired: RetiredSource[];
}

export const SOURCE_REL: string;
export const OUTPUTS: { rust: string; ts: string; docs: string };
export function readSource(text?: string): TelemetrySource;
export function staleOutputs(source?: TelemetrySource): { path: string; content: string }[];
