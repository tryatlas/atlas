import { useFeaturedAgentOffers } from "@/features/agents/lib/featured-agents";
import { useAgentRegistryStore } from "@/features/agents/stores/agent-registry-store";
import { openSettingsSection } from "@/features/settings/lib/open-settings";
import { useInstallAgent } from "../hooks/use-install-agent";
import { switchAgentForTab } from "../lib/switch-agent";
import { NoAgentStateView } from "./views/no-agent-state-view";
import { WelcomeGlow } from "./welcome-glow";

/**
 * An empty chat with no agent to run it: Atlas ships none (ADR-0032), so a
 * fresh profile starts here. It suggests a few well-known ones, each a
 * one-click install that puts this chat on it.
 */
export function NoAgentState({ tabId }: { tabId: string }) {
  const hydrated = useAgentRegistryStore((s) => s.hydrated);
  const listed = useAgentRegistryStore((s) => s.registryLoaded);
  const offers = useFeaturedAgentOffers();
  const { installing, install } = useInstallAgent((agentType) =>
    switchAgentForTab(tabId, agentType),
  );
  // Until the catalog answers, "no agent" only means "not known yet": saying
  // so would flash at every launch of a profile that has agents.
  if (!hydrated) return null;
  return (
    <NoAgentStateView
      backdrop={<WelcomeGlow />}
      offers={offers}
      loading={!listed}
      installing={installing}
      onInstall={(offer) => void install(offer.id, offer.label)}
      onBrowse={() => openSettingsSection("agents")}
    />
  );
}
