// Moving between the accounts this device is signed in to.
//
// An account is a server and a person on it. Changing it changes which
// organisations can be talked to, so the organisation on screen moves with it:
// `switchOrg` does both when there is one to go to, and this decides which.

import { toast } from "sonner";
import { auth, type AccountEntry, type SignedIn } from "@/features/auth/lib/auth-api";
import { useAuthStore } from "@/features/auth/stores/auth-store";
import { commsActions } from "@/features/comms/stores/comms-store";
import { useOrgStore } from "../stores/org-store";
import { isSyncedOrg, serverUrlOf, type Organisation } from "../types";
import { isOnServer } from "./org-server";
import { switchOrg } from "./org-switch";

/** The organisation to land in on `server`: the one the account was last
 *  acting for, else any of its. */
export function landingOrg(
  organisations: readonly Organisation[],
  server: string | null,
  lastRemoteId: string | null,
): Organisation | null {
  const there = organisations.filter((o) => isSyncedOrg(o) && serverUrlOf(o) === server);
  return there.find((o) => o.remoteId === lastRemoteId) ?? there[0] ?? null;
}

const warnNotPushed = (e: unknown) => console.warn("auth_set_active_org failed:", e);

/** The account menu's pick. */
export async function switchAccount(account: AccountEntry): Promise<void> {
  const { organisations, activeOrganisationId } = useOrgStore.getState();
  const target = landingOrg(organisations, account.server.url, account.activeOrgId);
  if (target && target.id !== activeOrganisationId) {
    // Asks about running agents and unsaved files first, and changes the
    // account only once the answer is yes.
    await switchOrg(target.id);
    return;
  }
  try {
    const snapshot = await auth.switchAccount(account.server.url);
    useAuthStore.getState().actions.setSnapshot(snapshot);
    if (snapshot.status === "signed-in") await followAccount(snapshot);
  } catch (e) {
    toast.error(typeof e === "string" ? e : "Couldn't switch accounts.");
  }
}

/**
 * The account changed under the organisation on screen: a sign-in finished, or
 * a switch had no organisation of its own to go to.
 *
 * Staying is right for a local organisation, and for one on this server. One
 * that is on another server has nobody to talk to here, so an organisation of
 * this account takes its place if there is one. If not, or if the person would
 * rather not stop their agents, it stays open with nothing connected.
 */
export async function followAccount(snapshot: SignedIn): Promise<void> {
  if (snapshot.orgs) {
    useOrgStore.getState().actions.mergeServerOrgs(snapshot.orgs, snapshot.server.url);
  }
  const { organisations, activeOrganisationId } = useOrgStore.getState();
  const active = organisations.find((o) => o.id === activeOrganisationId);
  if (!active) return;
  if (active.remoteId && isOnServer(active, snapshot.server)) {
    // A new session starts at the account's first organisation; this is the
    // one on screen.
    await auth.setActiveOrg(active.remoteId).catch(warnNotPushed);
    return;
  }

  if (active.remoteId) {
    const target = landingOrg(organisations, snapshot.server.url, snapshot.activeOrgId);
    if (target) {
      await switchOrg(target.id);
      if (useOrgStore.getState().activeOrganisationId === target.id) return;
    }
  }
  // Nothing on this server is on screen. Say so, or team chat would follow
  // whichever organisation the server listed first.
  commsActions().beginSwitch(null);
  await auth.setActiveOrg(null).catch(warnNotPushed);
  commsActions().endSwitch();
}
