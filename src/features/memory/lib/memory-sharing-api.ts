// Shared Cross-Agent Memory — TS bindings for the per-project toggles (sharing,
// and whether extraction reads sessions imported from outside Atlas) + handoff
// summarizer preference. Agents pull memory through the `atlas_memory` tools
// (ADR-0010); nothing is injected. These commands only read/write the two
// per-project settings files. Mirrors the plain-invoke pattern in
// `memory-policy-api.ts`.

import { invoke } from "@tauri-apps/api/core";

export type SummarizerMode = "raw" | "provider";

export interface SummarizerPref {
  /** "raw" = verbatim tail (default), "provider" = the user's own provider. */
  mode: SummarizerMode;
  /** Provider id (e.g. "anthropic") — only meaningful when mode === "provider". */
  provider: string;
  /** Model id (e.g. "claude-sonnet-4-5") — only meaningful when mode === "provider". */
  model: string;
}

/** Why extraction is on hold: the provider's last error, while Atlas waits to
 *  ask it again (`commands/memory_extract.rs`). */
export interface ExtractionPaused {
  provider: string;
  model: string;
  error: string;
  retryInSecs: number;
}

export const memorySharing = {
  getEnabled: (projectPath: string) => invoke<boolean>("memory_sharing_get", { projectPath }),
  setEnabled: (projectPath: string, enabled: boolean) =>
    invoke<void>("memory_sharing_set", { projectPath, enabled }),
  /** Whether extraction also reads sessions imported from outside Atlas (default false). */
  getFromExternalSessions: (projectPath: string) =>
    invoke<boolean>("memory_from_external_sessions_get", { projectPath }),
  setFromExternalSessions: (projectPath: string, enabled: boolean) =>
    invoke<void>("memory_from_external_sessions_set", { projectPath, enabled }),
  getSummarizer: (projectPath: string) =>
    invoke<SummarizerPref>("memory_summarizer_get", { projectPath }),
  setSummarizer: (projectPath: string, pref: SummarizerPref) =>
    invoke<void>("memory_summarizer_set", { projectPath, pref }),
  /** `null` while extraction runs, and when it was never set up. */
  getExtractionPaused: (projectPath: string) =>
    invoke<ExtractionPaused | null>("memory_extraction_paused", { projectPath }),
};
