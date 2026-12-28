import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AccountEntry, SignedIn } from "@/features/auth/lib/auth-api";
import { CLOUD_SERVER, selfHostedServer } from "@/test/servers";
import type { Organisation } from "../types";

// Which organisation a change of account lands in, and what Rust is told when
// there is none. The switch itself is `org-switch`'s, faked here.

const HOME = "http://localhost:8000";

const api = vi.hoisted(() => ({
  switchAccount: vi.fn(),
  setActiveOrg: vi.fn(async () => {}),
}));
vi.mock("@/features/auth/lib/auth-api", () => ({ auth: api }));
vi.mock("sonner", () => ({ toast: { error: vi.fn() } }));
vi.mock("@/features/auth/stores/auth-store", () => ({
  useAuthStore: { getState: () => ({ actions: { setSnapshot: () => {} } }) },
}));
vi.mock("@/features/comms/stores/comms-store", () => ({
  commsActions: () => ({ beginSwitch: () => {}, endSwitch: () => {} }),
}));

const state = {
  organisations: [] as Organisation[],
  activeOrganisationId: null as string | null,
  actions: { mergeServerOrgs: () => {} },
};
vi.mock("../stores/org-store", () => ({ useOrgStore: { getState: () => state } }));

const switchOrg = vi.hoisted(() => vi.fn());
vi.mock("./org-switch", () => ({ switchOrg }));

const { followAccount, landingOrg, switchAccount } = await import("./account-switch");

const org = (id: string, remoteId?: string, server?: string): Organisation => ({
  id,
  name: id,
  slug: id,
  syncEnabled: !!remoteId,
  remoteId,
  server,
});
const cloud = org("cloud", "r1");
const home1 = org("home1", "r1", HOME);
const home2 = org("home2", "r2", HOME);
const local = org("local");

const arrived = (over: Partial<SignedIn> = {}): SignedIn => ({
  status: "signed-in",
  server: selfHostedServer(),
  user: null,
  orgs: [],
  activeOrgId: "r2",
  commsOrgId: null,
  ...over,
});
const account = (over: Partial<AccountEntry> = {}): AccountEntry => ({
  server: selfHostedServer(),
  user: null,
  activeOrgId: "r2",
  active: false,
  ...over,
});

beforeEach(() => {
  vi.clearAllMocks();
  switchOrg.mockImplementation(async (id: string) => {
    state.activeOrganisationId = id;
  });
  state.organisations = [cloud, home1, home2, local];
  state.activeOrganisationId = cloud.id;
});

describe("landingOrg", () => {
  it("goes back to the one last acted for, else any on that server", () => {
    expect(landingOrg(state.organisations, HOME, "r2")).toBe(home2);
    expect(landingOrg(state.organisations, HOME, "gone")).toBe(home1);
    expect(landingOrg(state.organisations, null, "r2")).toBe(cloud);
    expect(landingOrg([cloud, local], HOME, null)).toBeNull();
  });
});

describe("switchAccount", () => {
  it("leaves the change of account to the organisation switch, which asks first", async () => {
    await switchAccount(account());
    expect(switchOrg).toHaveBeenCalledWith("home2");
    expect(api.switchAccount).not.toHaveBeenCalled();
  });

  it("changes the account alone when it has no organisation here", async () => {
    state.organisations = [cloud];
    api.switchAccount.mockResolvedValue(arrived());
    await switchAccount(account());
    expect(api.switchAccount).toHaveBeenCalledWith(HOME);
    // Nothing on screen is on that server, and Rust hears so.
    expect(api.setActiveOrg).toHaveBeenCalledWith(null);
  });
});

describe("followAccount", () => {
  it("moves off an organisation on another server", async () => {
    await followAccount(arrived());
    expect(switchOrg).toHaveBeenCalledWith("home2");
    expect(api.setActiveOrg).not.toHaveBeenCalled();
  });

  it("stays, connected to nothing, when the person would rather not move", async () => {
    switchOrg.mockResolvedValue(undefined);
    await followAccount(arrived());
    expect(state.activeOrganisationId).toBe("cloud");
    expect(api.setActiveOrg).toHaveBeenCalledWith(null);
  });

  it("stays in a local organisation", async () => {
    state.activeOrganisationId = local.id;
    await followAccount(arrived());
    expect(switchOrg).not.toHaveBeenCalled();
  });

  it("acts for the organisation on screen when it is on this server", async () => {
    await followAccount(arrived({ server: CLOUD_SERVER }));
    expect(switchOrg).not.toHaveBeenCalled();
    expect(api.setActiveOrg).toHaveBeenCalledWith("r1");
  });
});
