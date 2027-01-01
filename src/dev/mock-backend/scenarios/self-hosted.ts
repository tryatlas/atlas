// Signed in to somebody's own server (the community edition): its one
// organisation is on screen, the Atlas Cloud account is held beside it, and
// everything the server does not have is absent rather than greyed.

import { SELF_HOSTED_URL } from "../fixtures/accounts";
import { startSelfHosted } from "../fixtures/integrations";
import { ALL_PROJECTS, appState } from "../project";
import type { Scenario } from "../types";

export const selfHosted: Scenario = {
  name: "self-hosted",
  description: "Signed in to a self-hosted server — no chat, Agent, Spaces or remote control.",
  init: startSelfHosted,
  rawCommands: {
    bootstrap_app_state: () => {
      const { organisations, ...rest } = appState();
      const home = "org-home-local";
      return {
        ...rest,
        organisations: [
          ...organisations,
          {
            id: home,
            name: "Home Lab",
            slug: "home-lab",
            syncEnabled: true,
            remoteId: "org_home",
            server: SELF_HOSTED_URL,
          },
        ],
        workspaces: ALL_PROJECTS.map((p) => ({ ...p, orgId: home })),
        activeOrganisationId: home,
      };
    },
  },
};
