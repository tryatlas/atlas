// A fresh install: no agent, so the first chat suggests some
// (`no-agent-state.tsx`). Installing one works: the registry and the catalog
// are the real fixtures' with nothing installed until the user picks one.

import type { AgentCatalog } from "@/types/agent-catalog";
import type { AcpRegistryListing } from "@/features/agents/lib/agent-registry-api";
import { skillsHandlers } from "../fixtures/skills";
import type { Scenario } from "../types";

const installed = new Set<string>();

export const noAgents: Scenario = {
  name: "no-agents",
  description: "A fresh install: no agent yet, and the first chat suggesting some.",
  commands: {
    agents_catalog: async (args): Promise<AgentCatalog> => {
      const catalog = await skillsHandlers.agents_catalog(args);
      return { ...catalog, entries: catalog.entries.filter((e) => installed.has(e.id)) };
    },
    acp_registry_list: async (args): Promise<AcpRegistryListing> => {
      const listing = await skillsHandlers.acp_registry_list(args);
      return {
        ...listing,
        entries: listing.entries.map((e) => ({ ...e, installed: installed.has(e.id) })),
      };
    },
    acp_registry_install: (args) => {
      installed.add(String(args.agentId));
      return skillsHandlers.acp_registry_install(args);
    },
  },
};
