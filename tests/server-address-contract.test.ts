import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expectFloor } from "./support/floor";
import { stripTsComments } from "./support/ipc";
import { isTestFile, walk } from "./support/walk";

/**
 * Atlas's own service addresses are written down once.
 *
 * An account can be on somebody's own server (ADR-0033), and then nothing of
 * theirs may reach Atlas Cloud. Every service address comes from the signed-in
 * account: `atlas_endpoints::Endpoints` in Rust, `webOrigin()` and the
 * account's `ServerView` in the renderer. A `https://app.tryatlas.cc/…` typed
 * anywhere else is right for everyone signed in to Atlas Cloud, which is
 * everyone who develops Atlas, and sends a self-hosted user's request or link
 * to the wrong company. Nothing else notices: it compiles, lints and works.
 *
 * So no file may name a service host of `tryatlas.cc` (`app`, `auth`, `chat`,
 * `ingest`, …) in code unless it is listed in `ALLOWED`. The public site, the
 * docs and the design gallery are the same for everyone and are not matched.
 */

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

/** A subdomain of tryatlas.cc, less the public ones. */
const SERVICE_HOST = /\b(?!(?:docs|design|www)\.)[a-z0-9-]+\.tryatlas\.cc\b/;

/** By exact path, each with why. An entry that no longer matches fails. */
const ALLOWED: Record<string, string> = {
  "crates/atlas-endpoints/src/endpoints.rs": "the one table of Atlas Cloud's services",
  "src/features/auth/lib/server-features.ts": "the web origin while nobody is signed in",
};

/** Rust comments, and the `mod tests` a source file ends with. */
const stripRust = (src: string) =>
  src
    .replace(/#\[cfg\(test\)\]\s*mod tests \{[\s\S]*$/, "")
    .replace(/^\s*\/\/.*$/gm, "")
    .replace(/\s\/\/ .*$/gm, "");

const rel = (file: string) => path.relative(REPO_ROOT, file).split(path.sep).join("/");

function sources(): { file: string; code: string }[] {
  const ts = walk(path.join(REPO_ROOT, "src"), [".ts", ".tsx"])
    .filter((f) => !isTestFile(f) && !/^src\/(dev|test)\//.test(rel(f)))
    .map((f) => ({ file: rel(f), code: stripTsComments(readFileSync(f, "utf8")) }));
  const rust = ["src-tauri/src", "crates"]
    .flatMap((dir) => walk(path.join(REPO_ROOT, dir), [".rs"]))
    .filter((f) => !/\/tests(\/|\.rs$)/.test(rel(f)))
    .map((f) => ({ file: rel(f), code: stripRust(readFileSync(f, "utf8")) }));
  return [...ts, ...rust];
}

describe("server address contract", () => {
  const all = sources();
  const naming = all.filter(({ code }) => SERVICE_HOST.test(code)).map(({ file }) => file);

  it("reads the sources it means to", () => {
    expectFloor(
      "TypeScript and Rust files under src/, src-tauri/src and crates/",
      all.length,
      1200,
    );
  });

  it("names Atlas Cloud's services only where the addresses are kept", () => {
    expect(naming.filter((file) => !(file in ALLOWED))).toEqual([]);
  });

  it("allows nothing that no longer needs it", () => {
    expect(Object.keys(ALLOWED).filter((file) => !naming.includes(file))).toEqual([]);
  });
});
