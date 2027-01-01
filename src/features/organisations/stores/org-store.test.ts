import { beforeEach, describe, expect, it, vi } from "vitest";

// The store pulls in Tauri IPC, sibling zustand stores and the app-state saver
// at import time; none of that is exercised by the merge logic under test.
vi.mock("sonner", () => ({
  toast: Object.assign(() => {}, { error: () => {}, success: () => {} }),
}));
vi.mock("@/features/log/lib/log", () => ({ logEvent: () => {} }));
const scheduleAppStateSave = vi.fn();
vi.mock("@/features/app/stores/app-store", () => ({
  scheduleAppStateSave: () => scheduleAppStateSave(),
}));
vi.mock("@/features/projects/stores/project-store", () => ({
  useProjectStore: { getState: () => ({ projects: [], actions: {} }) },
}));
const attributed: (string | null)[] = [];
vi.mock("../lib/org-telemetry", () => ({
  syncOrgTelemetry: (id: string | null) => attributed.push(id),
}));
vi.mock("@/features/auth/lib/auth-api", () => ({ auth: {} }));
vi.mock("@/features/auth/stores/auth-store", () => ({
  useAuthStore: { getState: () => ({ snapshot: { status: "signed-out" }, actions: {} }) },
}));

const { useOrgStore } = await import("./org-store");
type Org = import("../types").Organisation;

const linked = (over: Partial<Org> = {}): Org => ({
  id: "local-1",
  name: "Acme",
  slug: "acme",
  syncEnabled: true,
  remoteId: "srv-1",
  ...over,
});

const server = (name: string, id = "srv-1") => ({ id, name, role: "admin" as const });

beforeEach(() => {
  scheduleAppStateSave.mockClear();
  useOrgStore.setState({ organisations: [], activeOrganisationId: null });
});

describe("mergeServerOrgs — reconciling names of already-linked orgs", () => {
  it("takes a renamed server org's name onto the linked local row and persists", () => {
    useOrgStore.setState({ organisations: [linked()] });

    useOrgStore.getState().actions.mergeServerOrgs([server("Acme Corp")], null);

    const [org] = useOrgStore.getState().organisations;
    expect(org.name).toBe("Acme Corp");
    // Identity + local-only fields survive: the rename is a patch, not a re-add.
    expect(org.id).toBe("local-1");
    expect(org.remoteId).toBe("srv-1");
    expect(org.slug).toBe("acme");
    expect(useOrgStore.getState().organisations).toHaveLength(1);
    expect(scheduleAppStateSave).toHaveBeenCalledTimes(1);
  });

  it("does not write or save when the server names already match", () => {
    const before = [linked()];
    useOrgStore.setState({ organisations: before });

    useOrgStore.getState().actions.mergeServerOrgs([server("Acme")], null);

    expect(useOrgStore.getState().organisations).toBe(before);
    expect(scheduleAppStateSave).not.toHaveBeenCalled();
  });

  it("leaves local-only orgs alone and still adds unseen server orgs", () => {
    const local: Org = { id: "local-2", name: "Scratch", slug: "scratch", syncEnabled: false };
    useOrgStore.setState({ organisations: [linked(), local] });

    useOrgStore
      .getState()
      .actions.mergeServerOrgs([server("Acme Renamed"), server("Beta", "srv-2")], null);

    const orgs = useOrgStore.getState().organisations;
    expect(orgs.map((o) => o.name)).toEqual(["Acme Renamed", "Scratch", "Beta"]);
    expect(orgs[2]).toMatchObject({ remoteId: "srv-2", syncEnabled: true, slug: "beta" });
  });

  it("keeps the active org pointer when the active org is renamed", () => {
    useOrgStore.setState({ organisations: [linked()], activeOrganisationId: "local-1" });

    useOrgStore.getState().actions.mergeServerOrgs([server("Acme Corp")], null);

    expect(useOrgStore.getState().activeOrganisationId).toBe("local-1");
  });
});

describe("unlinkOrg — after leaving the only org", () => {
  it("drops the server link and sync, keeping the org and its identity", () => {
    useOrgStore.setState({ organisations: [linked()], activeOrganisationId: "local-1" });

    useOrgStore.getState().actions.unlinkOrg("local-1");

    const [org] = useOrgStore.getState().organisations;
    expect(org).toMatchObject({ id: "local-1", name: "Acme", syncEnabled: false });
    expect(org.remoteId).toBeUndefined();
    expect(useOrgStore.getState().activeOrganisationId).toBe("local-1");
    expect(scheduleAppStateSave).toHaveBeenCalledTimes(1);
  });

  it("is a no-op for an org that is already local", () => {
    const local: Org = { id: "local-2", name: "Scratch", slug: "scratch", syncEnabled: false };
    const before = [local];
    useOrgStore.setState({ organisations: before });

    useOrgStore.getState().actions.unlinkOrg("local-2");

    expect(useOrgStore.getState().organisations).toBe(before);
    expect(scheduleAppStateSave).not.toHaveBeenCalled();
  });
});

describe("organisations on more than one server", () => {
  const HOME = "http://localhost:8000";
  const merge = (orgs: ReturnType<typeof server>[], on: string | null) =>
    useOrgStore.getState().actions.mergeServerOrgs(orgs, on);

  it("keeps two servers' organisations apart, though they share an id", () => {
    useOrgStore.setState({ organisations: [linked()] });
    merge([server("Home Lab")], HOME);

    const orgs = useOrgStore.getState().organisations;
    expect(orgs.map((o) => [o.name, o.server ?? null, o.remoteId])).toEqual([
      ["Acme", null, "srv-1"],
      ["Home Lab", HOME, "srv-1"],
    ]);
    // And each is still found by its own server the next time.
    merge([server("Home Lab 2")], HOME);
    merge([server("Acme 2")], null);
    expect(useOrgStore.getState().organisations.map((o) => o.name)).toEqual([
      "Acme 2",
      "Home Lab 2",
    ]);
  });

  it("adopts a same-named local organisation for Atlas Cloud, never for another server", () => {
    const local: Org = { id: "local-2", name: "Acme", slug: "acme", syncEnabled: false };
    useOrgStore.setState({ organisations: [local] });
    merge([server("Acme")], HOME);
    expect(useOrgStore.getState().organisations[0]).toEqual(local);
    expect(useOrgStore.getState().organisations).toHaveLength(2);

    merge([server("Acme", "srv-9")], null);
    expect(useOrgStore.getState().organisations[0]).toMatchObject({
      id: "local-2",
      remoteId: "srv-9",
    });
  });

  it("forgets the server with the link", () => {
    useOrgStore.setState({ organisations: [linked({ server: HOME })] });
    useOrgStore.getState().actions.unlinkOrg("local-1");
    expect(useOrgStore.getState().organisations[0].server).toBeUndefined();
  });

  it("tells analytics nothing of an organisation on somebody's own server", () => {
    useOrgStore.setState({ organisations: [linked(), linked({ id: "local-3", server: HOME })] });
    attributed.length = 0;
    useOrgStore.getState().actions.setActiveOrganisation("local-3");
    useOrgStore.getState().actions.setActiveOrganisation("local-1");
    expect(attributed).toEqual([null, "local-1"]);
  });
});
