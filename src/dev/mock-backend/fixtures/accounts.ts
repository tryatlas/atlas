// The two servers the mock account can be on, and the accounts held on each.
//
// Signing in to "Local server" gets the community edition: no chat, calls,
// Spaces, agent, remote control or public links, so every place those are
// drawn can be looked at without them. `http://localhost:8000` is ready, a
// `192.168.` address is ready over plain http and so warns first, and the
// other addresses below each show one of the messages a check can come back
// with.

import type { ServerProbe, ServerView } from "@/features/auth/lib/auth-api";

export const CLOUD: ServerView = {
  kind: "cloud",
  url: null,
  webUrl: "https://app.tryatlas.cc",
  chatUrl: "https://chat.tryatlas.cc",
  features: {},
};

export const SELF_HOSTED_URL = "http://localhost:8000";

export const SELF_HOSTED: ServerView = {
  kind: "selfHosted",
  url: SELF_HOSTED_URL,
  webUrl: SELF_HOSTED_URL,
  chatUrl: `${SELF_HOSTED_URL}/chat`,
  features: {
    sync: true,
    groups: true,
    models: true,
    axis: true,
    chat: false,
    calls: false,
    spaces: false,
    agent: false,
    remoteControl: false,
    sharedThreads: false,
    billing: false,
  },
};

/** `auth_probe_server`: one address per answer. */
export function probe(address: string): ServerProbe {
  const typed = address.trim().replace(/\/+$/, "");
  if (typed === SELF_HOSTED_URL || typed === "localhost:8000") {
    return { kind: "ready", url: SELF_HOSTED_URL, features: SELF_HOSTED.features };
  }
  if (typed.includes("192.168.")) {
    const url = typed.includes("://") ? typed : `http://${typed}`;
    return {
      kind: "unencrypted",
      url,
      edition: "community",
      features: SELF_HOSTED.features,
      message:
        "Anyone on the same network could read your sign-in and your work. " +
        "Go on only if you trust this network.",
    };
  }
  if (typed.includes("new")) {
    return {
      kind: "needsSetup",
      url: typed,
      setupUrl: `${typed}/setup`,
      message: "This server has no account yet.",
    };
  }
  if (typed.includes("127.0.0.1")) {
    return {
      kind: "elsewhere",
      url: SELF_HOSTED_URL,
      message: `This server calls itself ${SELF_HOSTED_URL}.`,
    };
  }
  return { kind: "refused", message: `Nothing answered at ${typed}. Is the server running?` };
}
