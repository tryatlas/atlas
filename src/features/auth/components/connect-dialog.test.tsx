// @vitest-environment happy-dom
//
// Where the dialog offers to go once a sign-in lands.

import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { switchOrg } from "@/features/organisations/lib/org-switch";
import { useOrgStore } from "@/features/organisations/stores/org-store";
import type { Organisation } from "@/features/organisations/types";
import { selfHostedServer } from "@/test/servers";
import { useAuthStore } from "../stores/auth-store";
import { ConnectDialog } from "./connect-dialog";

vi.mock("@/features/organisations/lib/org-switch", () => ({ switchOrg: vi.fn() }));

const HOME = "http://localhost:8000";
const org = (over: Partial<Organisation>) => ({ members: [], ...over }) as unknown as Organisation;
const PERSONAL = org({ id: "local", name: "Personal" });

beforeEach(() => {
  vi.clearAllMocks();
  useOrgStore.setState({ organisations: [PERSONAL], activeOrganisationId: "local" });
  useAuthStore.setState({
    dialogOpen: true,
    arrived: true,
    choice: null,
    error: null,
    snapshot: {
      status: "signed-in",
      server: selfHostedServer(),
      user: null,
      orgs: [{ id: "r-dev", name: "dev", role: "admin" }],
      activeOrgId: "r-dev",
      commsOrgId: null,
    },
  });
});
afterEach(cleanup);

it("offers the account's organisation once this window lists it, and goes to that one", () => {
  render(<ConnectDialog />);
  // Not listed yet: nowhere to go, and not a reason to close either.
  expect(screen.queryByRole("button", { name: /Switch to/ })).toBeNull();
  expect(useAuthStore.getState().dialogOpen).toBe(true);

  act(() =>
    useOrgStore.setState({
      organisations: [
        PERSONAL,
        org({ id: "other", name: "Other", remoteId: "r-other", server: HOME }),
        // The same id on another server is another organisation.
        org({ id: "cloud-dev", name: "dev", remoteId: "r-dev" }),
        org({ id: "home-dev", name: "dev", remoteId: "r-dev", server: HOME }),
      ],
    }),
  );
  fireEvent.click(screen.getByRole("button", { name: "Switch to dev" }));
  expect(switchOrg).toHaveBeenCalledExactlyOnceWith("home-dev");
});

it("closes when the organisation on screen is the account's already", () => {
  useOrgStore.setState({
    organisations: [org({ id: "home-dev", name: "dev", remoteId: "r-dev", server: HOME })],
    activeOrganisationId: "home-dev",
  });
  render(<ConnectDialog />);
  expect(useAuthStore.getState().dialogOpen).toBe(false);
});
