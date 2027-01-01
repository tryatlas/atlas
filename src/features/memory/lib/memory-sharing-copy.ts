// What the Memory panel's summarizer popover says. Kept here, tested, so the
// copy can't drift from what the backend does again (it once said "injected"
// and "no model call" while extraction went to the gateway).

import type { ExtractionPaused } from "./memory-sharing-api";

/** The popover's lead line. */
export const HANDOFF_HINT =
  "How the previous session's last turns are condensed before the next agent reads them in its memory briefing.";

/** Shown under the mode switch when Raw is chosen. */
export const RAW_HINT =
  "Raw: the next agent reads the last turns as written (redacted). No model call for the handoff.";

/** Always shown: when extraction runs and where the excerpt goes. */
export const EXTRACTION_NOTE =
  "With Provider chosen and Shared on, Atlas also sends a redacted excerpt of long sessions to that provider, on your own key, to extract decisions and facts. Otherwise nothing is extracted.";

/** Shown while no provider key is set, when Provider can't be chosen. */
export const NEEDS_PROVIDER_KEY =
  "Provider needs a key. Without one, Atlas extracts no memories from your sessions.";

/** Shown once Provider is chosen: what choosing it sends at once. */
export const BACKLOG_NOTE =
  "Choosing a provider also reads up to 30 recent sessions of this project, from the last 14 days, in up to 90 requests.";

/** Why nothing is being learned right now, and when Atlas asks again. */
export function pausedNote(p: ExtractionPaused): string {
  const minutes = Math.max(1, Math.ceil(p.retryInSecs / 60));
  return `Extraction is on hold: ${p.provider} answered "${p.error}". Atlas asks again in ${minutes} min.`;
}

/** The switch that lets extraction read sessions Atlas did not host. */
export const EXTERNAL_SESSIONS_LABEL = "Learn from sessions outside Atlas";

/** What that switch does, said plainly: what is read and where it goes. */
export const EXTERNAL_SESSIONS_HINT =
  "Also extracts memories from coding-agent sessions Atlas imported from your terminal. Their transcripts are sent to the extraction model, the same as in-app sessions. Off by default.";

/** Shown instead while Shared is off, when the switch can't do anything. */
export const EXTERNAL_SESSIONS_NEEDS_SHARING = "Turn on Shared to use this.";
