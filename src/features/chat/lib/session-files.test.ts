// @vitest-environment happy-dom
import { renderHook, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { tauri } from "@/test/tauri-fake";
import { pathsByCall, useSessionFiles, type SessionFile } from "./session-files";

vi.mock("@tauri-apps/api/core", () => import("@/test/tauri-core"));
vi.mock("@tauri-apps/api/event", () => import("@/test/tauri-event"));

const file: SessionFile = {
  path: "a.ts",
  toolCallIds: ["first", "later"],
  turns: 2,
  lastTurnSeq: 3,
  created: false,
  deleted: false,
  outOfRepo: false,
  added: null,
  removed: null,
};

it("indexes each recorded write by call, including earlier turns but not outside paths", () => {
  const paths = pathsByCall([
    file,
    { ...file, path: "b.ts", toolCallIds: ["later"] },
    { ...file, path: "../outside", outOfRepo: true },
  ]);
  expect(paths.get("first")).toEqual(["a.ts"]);
  expect(paths.get("later")).toEqual(["a.ts", "b.ts"]);
});

it("never renders the previous session's files while switching chats", async () => {
  tauri.handle({ capture_session_files: ({ sessionId }) => (sessionId === "a" ? [file] : []) });
  const seen: SessionFile[][] = [];
  const { result, rerender, unmount } = renderHook(
    (id) => {
      const files = useSessionFiles("/repo", id);
      if (id === "b") seen.push(files);
      return files;
    },
    { initialProps: "a" },
  );
  await waitFor(() => expect(result.current).toEqual([file]));
  rerender("b");
  expect(seen[0]).toEqual([]);
  unmount();
});
