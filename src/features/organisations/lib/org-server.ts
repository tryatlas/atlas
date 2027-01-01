// Which server an organisation is on.
//
// A window lists the organisations of every account this device holds, beside
// the local ones. An organisation's `remoteId` means something only to the
// server that minted it, so it is read through here before it goes anywhere:
// one that belongs to another server is, for now, an organisation with nobody
// to talk to.

import { useAuthStore } from "@/features/auth/stores/auth-store";
import type { ServerView } from "@/features/auth/lib/auth-api";
import { useOrgStore } from "../stores/org-store";
import { serverUrlOf, type Organisation } from "../types";

type Linked = Pick<Organisation, "remoteId" | "server">;

/** Is `org` on `server`? Yes for a local-only one, which is on none, and while
 *  no server is known: a persisted organisation is read at launch before the
 *  credential is, and its readers wait for the sign-in themselves. */
export function isOnServer(org: Linked, server: ServerView | null): boolean {
  return !org.remoteId || !server || serverUrlOf(org) === server.url;
}

/** The id `org` goes by on the server signed in to, or `null`. */
export function remoteIdHere(
  org: Linked | null | undefined,
  server: ServerView | null = useAuthStore.getState().server,
): string | null {
  return org?.remoteId && isOnServer(org, server) ? org.remoteId : null;
}

/** `remoteIdHere` for the organisation on screen. */
export function useActiveRemoteOrgId(): string | null {
  const server = useAuthStore((s) => s.server);
  return useOrgStore((s) =>
    remoteIdHere(
      s.organisations.find((o) => o.id === s.activeOrganisationId),
      server,
    ),
  );
}
