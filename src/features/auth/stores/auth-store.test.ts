import { beforeEach, expect, it, vi } from "vitest";
import { useAuthStore } from "./auth-store";
import { auth, type AuthSnapshot, type SignedIn } from "../lib/auth-api";
import { CLOUD_SERVER, selfHostedServer } from "@/test/servers";
import { identify, resetIdentity } from "@/features/telemetry/posthog-client";
vi.mock("../lib/auth-api", () => ({
  auth: {
    signIn: vi.fn(),
    cancelSignIn: vi.fn(async () => ({ status: "signed-out" })),
    snapshot: vi.fn(),
    accounts: vi.fn(async () => ({ accounts: [], recentServers: [] })),
    probeServer: vi.fn(),
  },
}));
vi.mock("@/features/telemetry/posthog-client", () => ({
  identify: vi.fn(),
  resetIdentity: vi.fn(),
}));
beforeEach(() => {
  vi.clearAllMocks();
  useAuthStore.setState({
    server: null,
    accounts: [],
    recentServers: [],
    arrived: false,
    backingOut: false,
    choice: null,
    snapshot: { status: "signed-out" },
    starting: false,
    dialogOpen: false,
    error: null,
  });
});
it("keeps a failed grant visible for retry", async () => {
  vi.mocked(auth.signIn).mockResolvedValue({
    status: "connecting",
    server: CLOUD_SERVER,
    userCode: "abc",
    verificationUri: "https://example.test",
    expiresAt: "later",
  });
  await useAuthStore.getState().actions.beginSignIn();
  await useAuthStore.getState().actions.submitChoice();
  useAuthStore.getState().actions.setSnapshot({ status: "signed-out" });
  useAuthStore.getState().actions.setError("Grant expired");
  expect(useAuthStore.getState()).toMatchObject({
    dialogOpen: true,
    error: "Grant expired",
    starting: false,
  });
});
it("ignores the sign-in result after cancellation", async () => {
  let resolve!: (snapshot: AuthSnapshot) => void;
  vi.mocked(auth.signIn).mockReturnValue(
    new Promise((done) => {
      resolve = done;
    }),
  );
  await useAuthStore.getState().actions.beginSignIn();
  const starting = useAuthStore.getState().actions.submitChoice();
  await useAuthStore.getState().actions.cancelSignIn();
  resolve({
    status: "connecting",
    server: CLOUD_SERVER,
    userCode: "abc",
    verificationUri: "https://example.test",
    expiresAt: "later",
  });
  await starting;
  expect(useAuthStore.getState()).toMatchObject({
    snapshot: { status: "signed-out" },
    dialogOpen: false,
    starting: false,
  });
});

const store = () => useAuthStore.getState();
const HOME = "http://localhost:8000";
const signedIn = (over: Partial<SignedIn> = {}): SignedIn => ({
  status: "signed-in",
  server: CLOUD_SERVER,
  user: { id: "u1", name: "Jane", email: "jane@example.com", avatarPath: null },
  orgs: [],
  activeOrgId: null,
  commsOrgId: null,
  ...over,
});
const connecting = (server = CLOUD_SERVER): AuthSnapshot => ({
  status: "connecting",
  server,
  userCode: "abc",
  verificationUri: "https://example.test",
  expiresAt: "later",
});

it("asks which server first, and contacts none until Continue", async () => {
  vi.mocked(auth.accounts).mockResolvedValue({
    accounts: [],
    recentServers: ["http://10.0.0.4:8000", HOME],
  });
  await store().actions.beginSignIn();
  // The address used before is filled in; the choice is still theirs.
  expect(store().choice).toEqual({ kind: "cloud", address: "http://10.0.0.4:8000", probe: null });
  expect(store().recentServers).toEqual(["http://10.0.0.4:8000", HOME]);
  expect(auth.signIn).not.toHaveBeenCalled();
  expect(auth.probeServer).not.toHaveBeenCalled();
});

it("signs in at the address the server answered with", async () => {
  vi.mocked(auth.probeServer).mockResolvedValue({ kind: "ready", url: HOME, features: {} });
  vi.mocked(auth.signIn).mockResolvedValue(connecting(selfHostedServer()));
  await store().actions.beginSignIn();
  store().actions.setChoice({ kind: "selfHosted", address: "localhost:8000/" });
  await store().actions.submitChoice();
  expect(auth.probeServer).toHaveBeenCalledWith("localhost:8000/");
  expect(auth.signIn).toHaveBeenCalledWith({ kind: "selfHosted", url: HOME });
});

it("uses the address a server calls itself only when Continue is pressed on it", async () => {
  vi.mocked(auth.probeServer)
    .mockResolvedValueOnce({
      kind: "elsewhere",
      url: HOME,
      message: "It calls itself something else.",
    })
    .mockResolvedValueOnce({ kind: "ready", url: HOME, features: {} });
  vi.mocked(auth.signIn).mockResolvedValue(connecting(selfHostedServer()));
  await store().actions.beginSignIn();
  store().actions.setChoice({ kind: "selfHosted", address: "http://127.0.0.1:8000" });
  await store().actions.submitChoice();
  expect(auth.signIn).not.toHaveBeenCalled();
  await store().actions.submitChoice();
  expect(auth.probeServer).toHaveBeenLastCalledWith(HOME);
  expect(auth.signIn).toHaveBeenCalledOnce();
});

it("signs in over plain http only after the warning is accepted", async () => {
  const url = "http://192.168.0.229:8000";
  vi.mocked(auth.probeServer).mockResolvedValue({
    kind: "unencrypted",
    url,
    edition: "community",
    features: {},
    message: "Not encrypted.",
  });
  vi.mocked(auth.signIn).mockResolvedValue(connecting(selfHostedServer()));
  await store().actions.beginSignIn();
  store().actions.setChoice({ kind: "selfHosted", address: url });
  await store().actions.submitChoice();
  expect(auth.signIn).not.toHaveBeenCalled();
  // Another address is another question.
  store().actions.setChoice({ address: "192.168.0.229:8000" });
  await store().actions.submitChoice();
  expect(auth.signIn).not.toHaveBeenCalled();
  await store().actions.submitChoice();
  expect(auth.signIn).toHaveBeenCalledExactlyOnceWith({ kind: "selfHosted", url });
});

it("drops the answer about an address that has been edited since", async () => {
  let answer!: (p: Awaited<ReturnType<typeof auth.probeServer>>) => void;
  vi.mocked(auth.probeServer).mockReturnValue(new Promise((done) => (answer = done)));
  await store().actions.beginSignIn();
  store().actions.setChoice({ kind: "selfHosted", address: HOME });
  const checking = store().actions.submitChoice();
  store().actions.setChoice({ address: "http://elsewhere:8000" });
  answer({ kind: "ready", url: HOME, features: {} });
  await checking;
  expect(auth.signIn).not.toHaveBeenCalled();
  expect(store().choice).toMatchObject({ address: "http://elsewhere:8000", probe: null });
});

it("keeps the dialog while an account in use is reported again behind it", async () => {
  store().actions.setSnapshot(signedIn());
  await store().actions.beginSignIn();
  store().actions.setSnapshot(signedIn({ orgs: [{ id: "o", name: "O", role: "admin" }] }));
  expect(store()).toMatchObject({ dialogOpen: true, choice: { kind: "cloud" } });
});

it("stays on the server in use until the new sign-in lands", async () => {
  store().actions.setSnapshot(signedIn());
  await store().actions.beginSignIn();
  store().actions.setSnapshot(connecting(selfHostedServer()));
  expect(store().server).toEqual(CLOUD_SERVER);
  store().actions.setSnapshot(signedIn({ server: selfHostedServer() }));
  // The dialog stays, to say who signed in and where they could go next.
  expect(store()).toMatchObject({
    dialogOpen: true,
    arrived: true,
    choice: null,
    server: { url: HOME },
  });
  store().actions.closeDialog();
  expect(store()).toMatchObject({ dialogOpen: false, arrived: false });
});

it("a sign-in that lands behind a closed dialog opens nothing", async () => {
  await store().actions.beginSignIn();
  store().actions.setSnapshot(connecting(selfHostedServer()));
  store().actions.closeDialog();
  store().actions.setSnapshot(signedIn({ server: selfHostedServer() }));
  expect(store()).toMatchObject({ dialogOpen: false, arrived: false });
});

it("goes back from the code to the choice, and the account in use has not landed", async () => {
  store().actions.setSnapshot(signedIn());
  await store().actions.beginSignIn();
  store().actions.setChoice({ kind: "selfHosted", address: HOME });
  store().actions.setSnapshot(connecting(selfHostedServer()));
  // Rust reports the account in use again, as it does when a grant is dropped.
  vi.mocked(auth.cancelSignIn).mockImplementation(async () => {
    store().actions.setSnapshot(signedIn());
    return signedIn();
  });
  await store().actions.backToChoice();
  expect(auth.cancelSignIn).toHaveBeenCalledOnce();
  expect(store()).toMatchObject({
    dialogOpen: true,
    arrived: false,
    choice: { kind: "selfHosted", address: HOME, probe: null },
    snapshot: { status: "signed-in" },
  });
});

it("a sign-in that beats Back to it has landed all the same", async () => {
  store().actions.setSnapshot(signedIn());
  await store().actions.beginSignIn();
  store().actions.setSnapshot(connecting(selfHostedServer()));
  // Approved in the browser as Back was pressed: Rust has the new account.
  vi.mocked(auth.cancelSignIn).mockResolvedValue(signedIn({ server: selfHostedServer() }));
  await store().actions.backToChoice();
  expect(store()).toMatchObject({
    arrived: true,
    choice: null,
    server: { url: HOME },
    backingOut: false,
  });
});

it("goes back from the check of a server without cancelling anything", async () => {
  await store().actions.beginSignIn();
  store().actions.setChoice({ kind: "selfHosted", address: "http://192.168.0.229:8000" });
  vi.mocked(auth.probeServer).mockResolvedValue({ kind: "refused", message: "No." });
  await store().actions.submitChoice();
  await store().actions.backToChoice();
  expect(auth.cancelSignIn).not.toHaveBeenCalled();
  expect(store().choice).toEqual({
    kind: "selfHosted",
    address: "http://192.168.0.229:8000",
    probe: null,
  });
});

it("shows why adding an account failed, though another one is still signed in", async () => {
  store().actions.setSnapshot(signedIn());
  await store().actions.beginSignIn();
  store().actions.setSnapshot(connecting(selfHostedServer()));
  // The order Rust sends them in (`auth_sign_in`).
  store().actions.setError("The code expired.");
  store().actions.setSnapshot(signedIn());
  expect(store()).toMatchObject({ dialogOpen: true, error: "The code expired." });
  store().actions.chooseAgain();
  expect(store()).toMatchObject({ error: null, choice: { kind: "cloud" } });
});

it("names nobody on a self-hosted server to analytics", () => {
  store().actions.setSnapshot(signedIn({ server: selfHostedServer() }));
  expect(identify).not.toHaveBeenCalled();
  expect(resetIdentity).toHaveBeenCalled();
  store().actions.setSnapshot(signedIn());
  expect(identify).toHaveBeenCalledOnce();
});
