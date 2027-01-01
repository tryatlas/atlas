import type { ServerProbe } from "./auth-api";

/** What a person calls the server at `url` (`null`: Atlas Cloud). */
export function serverName(url: string | null | undefined): string {
  if (!url) return "Atlas Cloud";
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}

/** What a person calls each part a server may have or lack, in the order the
 *  sign-in screen lists them. A name not here is not listed. The one list of
 *  these: `ServerFeature` is its keys, and `wire-shape-contract.test.ts` holds
 *  the names Rust acts on to it. */
const FEATURE_NAMES = {
  sync: "timeline sync",
  groups: "groups",
  models: "models",
  axis: "Axis",
  chat: "team chat",
  calls: "calls",
  spaces: "Spaces",
  agent: "organization agent",
  remoteControl: "remote control",
  sharedThreads: "shared threads",
} as const;

/** The names a self-hosted server answers with, for the parts it may lack. */
export type ServerFeature = keyof typeof FEATURE_NAMES;

/** What a server has and what it leaves out, as two lists of names. */
export function describeFeatures(features: Record<string, boolean>): {
  has: string[];
  lacks: string[];
} {
  const has: string[] = [];
  const lacks: string[] = [];
  for (const [feature, name] of Object.entries(FEATURE_NAMES)) {
    (features[feature] ? has : lacks).push(name);
  }
  return { has, lacks };
}

/** A server that answered over plain http. */
export type UnencryptedServer = Extract<ServerProbe, { kind: "unencrypted" }>;

/** The connect dialog's first page: the choice, and the address under it. */
export interface ServerChoice {
  kind: "cloud" | "selfHosted";
  /** What is in the address field. */
  address: string;
  /** What came of checking it, until it is edited. */
  probe: ServerProbe | null;
}
