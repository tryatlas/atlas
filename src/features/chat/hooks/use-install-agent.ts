import { useState } from "react";
import { toast } from "sonner";
import { acpRegistry } from "@/features/agents/lib/agent-registry-api";
import { agentTypeForRegistryId } from "@/features/agents/lib/featured-agents";
import { hydrateAgentRegistry } from "@/features/agents/stores/agent-registry-store";
import { withDeadline } from "../lib/with-deadline";

/**
 * One-click install of a suggested agent, for the chat surfaces that offer
 * them (the empty chat, the composer's agent picker).
 *
 * Installing writes the same installed-map entry the Marketplace writes (there
 * is no second install path); the binary, if any, is fetched by the first
 * connect. So "installed" here means "switchable now", which is why
 * `onInstalled` may switch to it immediately. It gets the agent's agentType.
 */
export function useInstallAgent(onInstalled: (agentType: string) => void): {
  /** The registry id being installed, or null. One at a time. */
  installing: string | null;
  install: (id: string, label: string) => Promise<void>;
} {
  const [installing, setInstalling] = useState<string | null>(null);

  const install = async (id: string, label: string) => {
    if (installing) return;
    setInstalling(id);
    try {
      // A settings write plus at most one registry refresh (30 s in Rust):
      // the row must not spin forever with every other row disabled.
      await withDeadline(acpRegistry.install(id), 60_000, `Installing ${label} has not finished`);
      // The catalog is what knows the installed agent's display alias, so the
      // agentType can only be resolved after this lands.
      await hydrateAgentRegistry();
      toast.success(`${label} installed`);
      onInstalled(agentTypeForRegistryId(id));
    } catch (e) {
      toast.error(`Couldn't install ${label}: ${String(e)}`);
    } finally {
      setInstalling(null);
    }
  };

  return { installing, install };
}
