// Which parts of Atlas the signed-in server has, and where its pages are.
//
// Atlas Cloud has everything. Somebody's own server says what it has, and what
// it leaves out is off: its way in is not drawn, nothing asks for it, no
// socket is dialled (client-contract.md in tryatlas/community, A8). So a feature that
// lives on the server is asked about here before it is drawn, and again where
// it is opened from, because a shortcut has no row to hide.

import { useAuthStore } from "../stores/auth-store";
import type { ServerView } from "./auth-api";
import type { ServerFeature } from "./server-name";

export type { ServerFeature };

/** Atlas Cloud's web app, for when nobody is signed in to say. */
const CLOUD_WEB_ORIGIN = "https://app.tryatlas.cc";

/** Its host, for the sign-in screen to name before anybody is signed in. */
export const CLOUD_WEB_HOST = new URL(CLOUD_WEB_ORIGIN).host;

export function serverHas(server: ServerView | null, feature: ServerFeature): boolean {
  return server?.kind !== "selfHosted" || server.features[feature] === true;
}

/** `serverHas` for the server signed in to. Signed out, everything is Atlas
 *  Cloud's: the locked entry points that say what signing in unlocks. */
export function useServerFeature(feature: ServerFeature): boolean {
  return useAuthStore((s) => serverHas(s.server, feature));
}

/** The same, outside React. */
export function hasServerFeature(feature: ServerFeature): boolean {
  return serverHas(useAuthStore.getState().server, feature);
}

/** Where the signed-in server's web pages are. */
export function webOrigin(): string {
  return useAuthStore.getState().server?.webUrl || CLOUD_WEB_ORIGIN;
}

/** Its host, as a person reads it: "app.tryatlas.cc", "localhost:8000". */
export function webHost(): string {
  return new URL(webOrigin()).host;
}
