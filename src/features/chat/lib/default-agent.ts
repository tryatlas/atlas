// Which coding agent a BRAND-NEW chat starts on.
//
// The `defaultAgent` setting — the current project's value when its
// `.atlas/config.toml` sets one — provided that agent is installed; the first
// installed agent otherwise; and `NO_AGENT_ID` when none is. Atlas ships no
// agent (ADR-0002, ADR-0032), so a fresh profile has nothing to start and the
// chat offers agents to install instead.
//
// The answer is synchronous, and an agent the catalog doesn't list as
// installed is never it: a session on one could not start. Before the
// catalog's first load that is every agent, so a chat opened at boot is on no
// agent for a moment; `watchInstalledAgents` moves it when the catalog lands.

import { NO_AGENT_ID, type SwitchableAgent } from "@/types/agent";
import { useAppStore } from "@/features/app/stores/app-store";
import { switchableAgentIds } from "@/features/agents/lib/agent-meta";
import { useAgentRegistryStore } from "@/features/agents/stores/agent-registry-store";
import { projectSettingNow } from "@/features/settings/lib/use-scoped-setting";
import { useSettingsStore } from "@/features/settings/stores/settings-store";
import { loadLastAgentPref } from "./last-agent-pref";

/** `wanted` when it names an installed agent that is on; null otherwise. */
export function installedAgent(wanted: string | null): SwitchableAgent | null {
  const id = wanted?.trim();
  if (!id) return null;
  const entry = useAgentRegistryStore.getState().catalogById[id];
  return entry?.installed && entry.enabled ? entry.agentType : null;
}

/** The agent a new chat starts on, or `NO_AGENT_ID` when none is installed. */
export function defaultAgentForNewSession(
  projectPath: string | null | undefined = useAppStore.getState().currentProject?.path,
): SwitchableAgent {
  return (
    installedAgent(projectSettingNow(projectPath, "defaultAgent")) ??
    switchableAgentIds()[0] ??
    NO_AGENT_ID
  );
}

/**
 * The agent a session the user starts opens on: the one they last picked in a
 * composer when `newSessionUsesLastAgent` is on and it is still installed,
 * else {@link defaultAgentForNewSession}. Sessions Atlas starts for a purpose
 * (a pull request guide) keep using the default.
 */
export function agentForNewSession(
  projectPath: string | null | undefined = useAppStore.getState().currentProject?.path,
): SwitchableAgent {
  const last = useSettingsStore.getState().settings.newSessionUsesLastAgent
    ? installedAgent(loadLastAgentPref())
    : null;
  return last ?? defaultAgentForNewSession(projectPath);
}
