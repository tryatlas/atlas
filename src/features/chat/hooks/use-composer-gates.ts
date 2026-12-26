// What the composer may do right now, per tab: the session's agent, or that
// there is none, a mode a resume could not restore, and a
// remote driver holding the seat. Plus the per-session seeds that ride along with the same reads.

import { switchableAgentOf } from "@/features/agents/lib/agent-meta";
import { NO_AGENT_ID, type SwitchableAgent } from "@/types/agent";
import { composerGates, sendStateOf } from "../lib/send-gate";
import { useChatStore } from "../stores/chat-store";
import { useRcRemoteDriver } from "../stores/rc-store";
import { useComposerModesSelfHeal } from "./use-composer-modes-self-heal";
import { useSessionProjectsFeed } from "./use-session-projects-feed";

export function useComposerGates({
  tabId,
  running,
  disabledProp,
}: {
  tabId: string;
  running: boolean;
  disabledProp: boolean;
}) {
  // The mode picker's self-heal and hung-boot backstop
  // (`use-composer-modes-self-heal.ts`).
  useComposerModesSelfHeal(tabId);
  // Narrow per-tab selectors — primitives only, no message-array refs. This
  // component otherwise would re-render on every streaming chunk because it
  // sits inside the active chat panel.
  const agentType = useChatStore((s) => s.sessions[tabId]?.agentType ?? NO_AGENT_ID);
  // `agentType` normalised for the composer sub-components (session scope,
  // agent switcher) + the label lookup. This used to be a hardcoded list of the
  // six first-party agents with everything else falling through to
  // "claude-code" — so every registry-installed agent showed up in the pill as
  // "Claude Code", and the grouped picker's current-agent highlight (and
  // session scope) pointed at the wrong agent. `switchableAgentOf` passes
  // external ids through and collapses only the legacy "custom" placeholder,
  // which is what the transcript and sidebar already did.
  const switchableAgent: SwitchableAgent = switchableAgentOf(agentType);

  // No agent installed locks the text area and the send button, not the
  // toolbar: the agent picker lives there, and it is where one is added.
  // This is not a composer disabled by an agent's *readiness*, which ADR-0002
  // bans; there is nothing to be ready.
  // A resume could not restore the user's mode (`ModeRestoreBar`): no send
  // until they pick one. Only the send — typing and the mode picker stay live.
  const unrestoredModeId = useChatStore((s) => s.sessions[tabId]?.unrestoredModeId);
  const acpSessionId = useChatStore((s) => s.sessions[tabId]?.acpSessionId);
  // Keeps the session's attached projects current for the project chips'
  // access toggles (`session-projects-store`).
  useSessionProjectsFeed(!!acpSessionId);
  // Someone else holds the session's remote-control seat (`RcDriverBar`):
  // nothing sends or queues from here until the owner takes over. Rust's
  // steering entry refuses it too; this is what lets the composer say so
  // rather than bounce an error. Stop stays live — it is the owner's.
  const remoteDriver = useRcRemoteDriver(acpSessionId) !== null;
  // The facts above, read through the one gate the send handler and the drain
  // read too (`send-gate.ts`): these three are what `planSubmit` and the send
  // button take.
  const { blockedByNoAgent, modeUnrestored, remoteDriving } = composerGates(
    sendStateOf({ agentType, acpSessionId, unrestoredModeId }, { remoteDriving: remoteDriver }),
    running,
  );
  const disabled = disabledProp || blockedByNoAgent;
  return {
    agentType,
    switchableAgent,
    disabled,
    modeUnrestored,
    acpSessionId,
    remoteDriving,
  };
}
