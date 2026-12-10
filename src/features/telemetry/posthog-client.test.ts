import { beforeEach, describe, expect, it, vi } from "vitest";

/**
 * The crash reporter keeps its own identity in posthog-js, apart from Rust's.
 * TELEMETRY.md promises that "Link usage data to my account" off means no
 * account linkage, and a `posthog.identify` is an irreversible merge — so the
 * renderer must hold the account back until the setting is known to be on.
 */

const posthog = {
  init: vi.fn(),
  identify: vi.fn(),
  reset: vi.fn(),
  get_distinct_id: vi.fn(() => "user-1"),
  group: vi.fn(),
  resetGroups: vi.fn(),
  register: vi.fn(),
  unregister: vi.fn(),
  opt_in_capturing: vi.fn(),
  opt_out_capturing: vi.fn(),
};
vi.mock("posthog-js", () => ({ default: posthog }));

let accountId: string | null = null;
vi.mock("./lib/telemetry-api", () => ({
  telemetryConfig: () =>
    Promise.resolve({
      enabled: true,
      host: "https://example.invalid",
      anonId: "device-1",
      accountId,
      usingDefaultKey: false,
      key: "phc_test",
    }),
}));

type Client = typeof import("./posthog-client");

async function freshClient(): Promise<Client> {
  vi.resetModules();
  return import("./posthog-client");
}

beforeEach(() => {
  vi.clearAllMocks();
  accountId = null;
});

describe("account linking", () => {
  it("holds the account back until the setting is known, then links", async () => {
    const c = await freshClient();
    await c.initTelemetry();
    c.identify({ distinctId: "user-1", orgId: "server-org" });
    expect(posthog.identify).not.toHaveBeenCalled();

    c.setLinkToAccount(true);
    expect(posthog.identify).toHaveBeenCalledWith("user-1", expect.anything());
  });

  it("never links while the setting is off, and resets when it turns off", async () => {
    const c = await freshClient();
    await c.initTelemetry();
    c.setLinkToAccount(true);
    c.identify({ distinctId: "user-1" });
    posthog.identify.mockClear();

    c.setLinkToAccount(false);
    expect(posthog.reset).toHaveBeenCalled();
    c.identify({ distinctId: "user-1" });
    expect(posthog.identify).not.toHaveBeenCalled();
  });

  it("resets a persisted account at init when linking was turned off first", async () => {
    const c = await freshClient();
    c.setLinkToAccount(false);
    await c.initTelemetry();
    expect(posthog.reset).toHaveBeenCalledWith({
      bootstrap: { distinctID: "device-1", isIdentifiedID: false },
    });
  });

  it("leaves the device person alone at init: no reset every launch", async () => {
    posthog.get_distinct_id.mockReturnValueOnce("device-1");
    const c = await freshClient();
    c.setLinkToAccount(false);
    await c.initTelemetry();
    expect(posthog.reset).not.toHaveBeenCalled();
  });

  /** `reset()` clears stored consent; with opt-out-by-default that silently
   *  turned crash reporting off after every sign-out. */
  it("stays opted in across a reset", async () => {
    const c = await freshClient();
    await c.initTelemetry();
    posthog.opt_in_capturing.mockClear();
    c.resetIdentity();
    expect(posthog.opt_in_capturing).toHaveBeenCalledWith({ captureEventName: false });
  });
});

const localGroup = { $groups: { organisation: "local-org" }, atlas_org_id: "local-org" };

describe("organisation grouping", () => {
  it("groups by the local id only, and keeps it across init and reset", async () => {
    const c = await freshClient();
    c.setOrgGroup("local-org");
    await c.initTelemetry();
    expect(posthog.register).toHaveBeenLastCalledWith(localGroup);

    c.setLinkToAccount(true);
    c.identify({ distinctId: "user-1", orgId: "server-org" });
    expect(JSON.stringify(posthog.register.mock.calls)).not.toContain("server-org");

    posthog.register.mockClear();
    c.resetIdentity();
    expect(posthog.register).toHaveBeenLastCalledWith(localGroup);
  });

  /** `posthog.group()` captures `$groupidentify` on every key change, local
   *  orgs included; PostHog showed it doing so from the desktop renderer. */
  it("never calls posthog.group", async () => {
    const c = await freshClient();
    await c.initTelemetry();
    c.setOrgGroup("local-org");
    c.setOrgGroup(null);
    expect(posthog.register).toHaveBeenCalledWith(localGroup);
    expect(posthog.group).not.toHaveBeenCalled();
  });
});

describe("consent", () => {
  /** PostHog showed one `$opt_in` per launch from the renderer. */
  it("opts in without capturing an $opt_in event", async () => {
    const c = await freshClient();
    await c.initTelemetry();
    expect(posthog.opt_in_capturing).toHaveBeenCalledWith({ captureEventName: false });
  });
});
