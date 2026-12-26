/**
 * What happens to open chat tabs when the set of installed agents changes: an
 * agent is uninstalled, or the first one is installed.
 *
 * Removing an agent in Settings → Agents drops its connection on the backend
 * and re-hydrates the catalog, so the marketplace and the picker update at
 * once — but nothing told the TAB. Deltas route by session id and the drop
 * produces none, so a tab bound to the removed agent kept its "Claude Code"
 * pill, its picker had no current agent, and the next send failed with
 * "not installed" — the UI read as stale until the user switched agents by
 * hand. This is the missing edge: the catalog shrinking is the signal.
 *
 * The other edge is a tab with no agent at all (`NO_AGENT_ID`: a fresh
 * profile, or a chat opened before the catalog loaded). It moves to an agent
 * as soon as there is one.
 */

import { NO_AGENT_ID, pluginIdForAgent } from "@/types/agent";
import type { AgentCatalogEntry } from "@/types/agent-catalog";
import { agentMeta } from "@/features/agents/lib/agent-meta";
import { useAgentRegistryStore } from "@/features/agents/stores/agent-registry-store";
import { useChatStore } from "../stores/chat-store";
import { projectPathForTab } from "./tab-project";
import { agentForNewSession } from "./default-agent";

/** External agents installed in `before` that `after` no longer lists as
 *  installed. Pure. An empty `before` is pre-hydration, not a mass uninstall,
 *  so it never reports anything. */
export function uninstalledBetween(
  before: AgentCatalogEntry[],
  after: AgentCatalogEntry[],
): string[] {
  if (before.length === 0) return [];
  const still = new Set(after.filter((e) => e.installed).map((e) => e.id));
  return before.filter((e) => e.installed && !still.has(e.id)).map((e) => e.id);
}

/** Settle every tab on a removed agent: an untouched tab (no session, no
 *  messages, nothing held) moves silently to the agent a new chat would start
 *  on; a tab with a conversation keeps it and shows the disconnected banner, which
 *  offers a switch or a reinstall. */
export function reconcileRemovedAgent(pluginId: string, label: string): void {
  const { sessions, actions } = useChatStore.getState();
  for (const [tabId, session] of Object.entries(sessions)) {
    if (pluginIdForAgent(session.agentType) !== pluginId) continue;
    const untouched =
      !session.acpSessionId && session.messages.length === 0 && !session.pendingSend;
    if (untouched) actions.switchChatAgent(tabId, agentForNewSession(projectPathForTab(tabId)));
  }
  actions.noteAgentRemoved(pluginId, `${label} was removed`);
}

/** Put every tab that has no agent on the one a new chat would start on, if
 *  there is one now. Such a tab was never bound, so there is nothing to lose;
 *  the store's switch, not the composer's, because the user picked nothing. */
export function adoptInstalledAgent(): void {
  const { sessions, actions } = useChatStore.getState();
  for (const [tabId, session] of Object.entries(sessions)) {
    if (session.agentType !== NO_AGENT_ID) continue;
    const agent = agentForNewSession(projectPathForTab(tabId));
    if (agent !== NO_AGENT_ID) actions.switchChatAgent(tabId, agent);
  }
}

/** Watch the catalog for installs and uninstalls and reconcile the tabs.
 *  Returns the unsubscribe. */
export function watchInstalledAgents(): () => void {
  return useAgentRegistryStore.subscribe((state, prev) => {
    if (state.catalog === prev.catalog) return;
    for (const id of uninstalledBetween(prev.catalog, state.catalog)) {
      reconcileRemovedAgent(id, agentMeta(id).label);
    }
    adoptInstalledAgent();
  });
}
