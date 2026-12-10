/**
 * Frontend telemetry — `posthog-js` for **client-side failures only** (React
 * render errors, uncaught window errors, unhandled rejections). All product /
 * usage analytics is emitted from Rust (`crate::telemetry`); the JS side never
 * captures usage events, pageviews, autocapture, or session recordings.
 *
 * Consent + identity come from Rust via the `telemetry_config` command, so the
 * browser shares the same anonymous `distinct_id` and opt-in state. Nothing is
 * sent until the user has opted in AND a PostHog key resolved server-side.
 */
import { telemetryConfig, type TelemetryConfig } from "./lib/telemetry-api";

type PostHogClient = (typeof import("posthog-js"))["default"];
/**
 * The SDK, once `initTelemetry` has loaded it. `posthog-js` is ~280 KB
 * minified and was statically imported here, which put it in the eager boot
 * set (parsed before first paint) although nothing can use it before the
 * `telemetry_config` IPC has answered. Loaded with a dynamic import instead;
 * null until then, and forever on an inert build. Not `dist/module.slim`:
 * that variant fetches its error-tracking extension remotely, which the
 * production CSP (`script-src 'self'`) blocks.
 */
let posthog: PostHogClient | null = null;

/** The account a renderer-side `identify` should attribute crashes to. */
export interface TelemetryIdentity {
  /** Atlas user id — becomes the posthog distinct id. */
  distinctId: string;
  email?: string;
  name?: string;
  orgId?: string | null;
}

let initialized = false; // initTelemetry ran
let started = false; // posthog.init() called (a key resolved)
let enabled = false; // live opt-in gate
/**
 * The signed-in account, held whether or not it has been applied yet.
 *
 * `initTelemetry()` is async and fire-and-forget from `main.tsx`, while the auth
 * restore broadcast can land first — so without this, a relaunch while signed in
 * would file that session's crashes against the anonymous device person. It is
 * also what turning `linkTelemetryToAccount` back on re-applies.
 */
let account: TelemetryIdentity | null = null;
/**
 * Mirrors the `linkTelemetryToAccount` setting, pushed by the settings store on
 * hydrate and on every change. `null` until that first push: the auth snapshot
 * can land before settings hydrate, and assuming the default (`true`) there
 * would send an irreversible merge for a user who had turned linking off.
 */
let linkToAccount: boolean | null = null;
/** The active local Organisation id, held across init and `posthog.reset()`. */
let activeOrg: string | null = null;
/** Rust's device id: the anonymous identity both sides share (TELEMETRY.md → Identity). */
let deviceId: string | null = null;

/**
 * Known-benign client errors we never report. These are common, undiagnosed,
 * and non-actionable across every Atlas build — sending them to PostHog just
 * burns event quota (they'd recur endlessly). Matched as substrings against the
 * error message + stack.
 *
 *  1. React's dev-only "state update on a not-yet-mounted component" warning —
 *     noise from async setState landing during mount; harmless, dev-only.
 *  2. `document`-not-defined ReferenceError from a bundled dependency that
 *     touches `document` off the main document context (e.g. a worker chunk).
 *  3. The browser's ResizeObserver loop notice: a layout that settles over two
 *     frames, reported by the engine and not a fault. It was most of the
 *     renderer's `$exception` volume in PostHog (21 of 35 over 30 days).
 */
const IGNORED_ERROR_PATTERNS: string[] = [
  "state update on a component that hasn't mounted yet",
  "Can't find variable: document",
  "document is not defined",
  "ResizeObserver loop",
];

function isIgnoredError(error: unknown): boolean {
  let text = "";
  if (error instanceof Error) {
    text = `${error.message}\n${error.stack ?? ""}`;
  } else if (typeof error === "string") {
    text = error;
  } else {
    text = safeString(error);
  }
  return IGNORED_ERROR_PATTERNS.some((p) => text.includes(p));
}

/**
 * Bootstrap from Rust once at startup. Initializes `posthog-js` with capturing
 * OFF, then opts in only if the user has enabled telemetry. Never throws.
 */
export async function initTelemetry(): Promise<void> {
  if (initialized) return;
  initialized = true;

  let cfg: TelemetryConfig;
  try {
    cfg = await telemetryConfig();
  } catch {
    return; // command unavailable → stay dark
  }
  if (!cfg.key) return; // inert build → never load posthog

  try {
    posthog = (await import("posthog-js")).default;
    posthog.init(cfg.key, {
      api_host: cfg.host,
      bootstrap: { distinctID: cfg.anonId },
      // Crash reporting only — disable every ambient capture surface.
      autocapture: false,
      capture_pageview: false,
      capture_pageleave: false,
      disable_session_recording: true,
      opt_out_capturing_by_default: true,
      persistence: "localStorage",
      // No feature flags, and — per the SDK docs — no remote config either.
      // Remote config is a <script> from us-assets.i.posthog.com with a fetch
      // fallback; the production CSP (script-src 'self', connect-src pinned to
      // the ingest host) refuses both, so in a packaged build every launch
      // logged two CSP violations for a feature this crash-only client never
      // used. Dev never showed it: Tauri applies no CSP to the Vite dev URL.
      advanced_disable_flags: true,
    });
    started = true;
    deviceId = cfg.anonId;
    setEnabled(cfg.enabled);
    // An account pushed by the auth store while we were still initialising
    // wins; otherwise the one Rust already attributes to (null when Rust is
    // signed out or not linking, so this never links what Rust would not).
    if (!account && cfg.accountId) account = { distinctId: cfg.accountId };
    // Linking was turned off before init: an account id an earlier, linked
    // session persisted to localStorage must not carry on into this one.
    if (linkToAccount === false && posthog.get_distinct_id() !== deviceId) resetPosthog();
    else applyOrg();
    applyIdentity();
  } catch {
    /* posthog init failure must never break app boot */
  }
}

/**
 * Attribute subsequent renderer events (crashes) to an Atlas account, merging
 * the anonymous device person into it. Mirrors what Rust does for product
 * events — posthog-js keeps its own distinct id in localStorage, so the two
 * sides have to be told separately.
 *
 * Safe to call before init: the identity is held and applied once ready, and
 * only while `linkTelemetryToAccount` is on (TELEMETRY.md → Consent).
 */
export function identify(id: TelemetryIdentity): void {
  if (!id.distinctId) return;
  account = id;
  applyIdentity();
}

function applyIdentity(): void {
  if (!account || linkToAccount !== true || !started || !enabled || !posthog) return;
  try {
    // No `posthog.group` here: `orgId` is the server's org id, and renderer
    // events are grouped by the local id alone (`setOrgGroup`), as Rust's are.
    posthog.identify(account.distinctId, {
      email: account.email,
      name: account.name,
      atlas_account: true,
      atlas_active_org_id: account.orgId ?? null,
    });
  } catch {
    /* never throw into the app */
  }
}

/**
 * Follow the "Link usage data to my account" setting. Off returns the renderer
 * to an anonymous identity even while signed in; on re-applies the account.
 */
export function setLinkToAccount(on: boolean): void {
  if (on === linkToAccount) return;
  linkToAccount = on;
  if (on) applyIdentity();
  else resetPosthog();
}

/**
 * Attribute subsequent renderer events to an Organisation.
 *
 * The mirror of Rust's `telemetry_set_org`: posthog-js keeps its own state, so
 * a crash reported from the renderer would otherwise land ungrouped even while
 * every Rust event carried the org. Registered as a super-property *as well as*
 * a group so it survives into `$exception` events, which is the only kind this
 * client sends.
 *
 * Called on every org change — including switches while signed out and to
 * local-only orgs, which is exactly the case sign-in-driven grouping missed.
 * Held across init, so the launch-time seed is not lost to the async boot.
 */
export function setOrgGroup(orgId: string | null): void {
  activeOrg = orgId;
  applyOrg();
}

function applyOrg(): void {
  if (!started || !posthog) return;
  try {
    // `register({ $groups })` is what `posthog.group()` does, minus the
    // `$groupidentify` it captures on every key change — which TELEMETRY.md
    // promises is never sent for a local-only org, and is Rust's to send.
    if (activeOrg) {
      posthog.register({ $groups: { organisation: activeOrg }, atlas_org_id: activeOrg });
    } else {
      posthog.register({ $groups: {} });
      posthog.unregister("atlas_org_id");
    }
  } catch {
    /* never throw into the app */
  }
}

/**
 * Return to an anonymous identity on sign-out.
 *
 * Not optional: `persistence: "localStorage"` means the account's distinct id
 * outlives the session, so without this the next person to use the machine
 * would inherit it.
 */
export function resetIdentity(): void {
  account = null;
  resetPosthog();
}

/**
 * Back to the device person. Three things `posthog.reset()` does that must be
 * undone: it mints a random distinct id (the bootstrap pins the device id
 * instead), it clears stored consent, which with `opt_out_capturing_by_default`
 * leaves capturing off until the next launch, and it drops groups and
 * super-properties.
 */
function resetPosthog(): void {
  if (!started || !posthog) return;
  try {
    posthog.reset(
      deviceId ? { bootstrap: { distinctID: deviceId, isIdentifiedID: false } } : undefined,
    );
    if (enabled) posthog.opt_in_capturing({ captureEventName: false });
  } catch {
    /* ignore */
  }
  applyOrg();
}

/** Flip capturing on/off — mirrors the Settings toggle / first-run consent. */
export function setEnabled(on: boolean): void {
  enabled = on;
  if (!started || !posthog) return;
  try {
    // No `$opt_in` event: it would be sent on every launch, and consent
    // changes are Rust's `telemetry_opt_in` / `telemetry_opt_out` to report.
    if (on) posthog.opt_in_capturing({ captureEventName: false });
    else posthog.opt_out_capturing();
  } catch {
    /* ignore */
  }
  // Opting in is the first moment an identity held back by the consent gate can
  // actually be applied.
  if (on) applyIdentity();
}

/**
 * Report a client-side failure. No-op unless posthog is started and the user
 * has opted in. Swallows all errors so telemetry can never crash the app.
 */
export function captureClientError(error: unknown, context: Record<string, unknown> = {}): void {
  if (!started || !enabled || !posthog) return;
  // Drop known-benign, non-actionable noise before it hits PostHog quota.
  if (isIgnoredError(error)) return;
  try {
    const raw = error instanceof Error ? error : new Error(safeString(error));
    // TELEMETRY.md's rule is "never send user content" — but a rejected
    // invoke's message routinely interpolates whatever the command touched:
    // absolute home paths, repo names, note ids, raw git/cargo stderr. Scrub
    // to shapes (paths → placeholders) rather than trusting each of ~365
    // command error strings to be clean, and cap the length so a stderr dump
    // cannot ride along.
    const err = new Error(scrubMessage(raw.message));
    err.name = raw.name;
    if (raw.stack) err.stack = scrubMessage(raw.stack);
    posthog.captureException(err, { $lib: "atlas-js", ...context });
  } catch {
    /* never throw into the app */
  }
}

/** Collapse identifying strings to their SHAPE. Order matters: home first.
 *  Exported for its test only. */
export function scrubMessage(text: string): string {
  return (
    text
      // Native Windows errors and JS stacks carry drive paths and UNC shares,
      // including spaces. Redact before the slash-only Unix matcher below.
      .replace(/\b[A-Za-z]:[\\/][^\r\n"'<>|)]+|\\\\[^\\\s]+\\[^\r\n"'<>|)]+/g, (path) => {
        const ext = /(\.[a-z0-9]{1,10})(?::\d+(?::\d+)?)?\s*$/i.exec(path)?.[1] ?? "";
        return `<path${ext}>`;
      })
      // Home directories, any user: `/Users/x/…` (mac), `/home/x/…` (linux).
      .replace(/\/(?:Users|home)\/[^/\s]+/g, "~")
      // Anything path-like that survives — keep the extension, drop the rest.
      .replace(/(?:~|\/)[\w.@-]+(?:\/[\w.@\-\u00C0-\uFFFF]+)+/g, (m) => {
        // Extension from the LEAF only \u2014 a dot in a middle segment is not one.
        const leaf = m.slice(m.lastIndexOf("/") + 1);
        const ext = leaf.includes(".") ? leaf.slice(leaf.lastIndexOf(".")) : "";
        return `<path${ext}>`;
      })
      // Bearer-ish tokens, defense in depth.
      .replace(/\b(?:ey[A-Za-z0-9_-]{20,}|ghp_[A-Za-z0-9]{20,}|sk-[A-Za-z0-9-]{20,})\b/g, "<token>")
      .slice(0, 600)
  );
}

function safeString(value: unknown): string {
  if (typeof value === "string") return value;
  try {
    return JSON.stringify(value) ?? "unknown error";
  } catch {
    return "unknown error";
  }
}
