// The servers a test's account can be on.

import type { ServerView } from "@/features/auth/lib/auth-api";

export const CLOUD_SERVER: ServerView = {
  kind: "cloud",
  url: null,
  host: "tryatlas.cc",
  webUrl: "https://app.tryatlas.cc",
  chatUrl: "https://chat.tryatlas.cc",
  features: {},
};

/** Somebody's own server: off is what it does not name, as on the wire. */
export function selfHostedServer(
  features: Record<string, boolean> = {},
  url = "http://localhost:8000",
): ServerView {
  return {
    kind: "selfHosted",
    url,
    host: new URL(url).host,
    webUrl: url,
    chatUrl: `${url}/chat`,
    features,
  };
}
