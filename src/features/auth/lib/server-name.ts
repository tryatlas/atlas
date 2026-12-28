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

/** The connect dialog's first page: the choice, and the address under it. */
export interface ServerChoice {
  kind: "cloud" | "selfHosted";
  /** What is in the address field. */
  address: string;
  /** What came of checking it, until it is edited. */
  probe: ServerProbe | null;
}
