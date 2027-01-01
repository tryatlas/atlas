// How each agent has used the project's memory since Atlas started, for the
// strip above the Activity list. A read leaves no trace in the record, so
// nothing announces it: this re-reads on mount, on focus and on every write
// (the health hook's shape).

import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { MEMORY_CHANGED_EVENT } from "../stores/shared-memory-store";
import { sharedMemory, type AgentUse } from "./shared-memory-api";

const DEBOUNCE_MS = 300;

export function useMemoryAgents(projectPath: string | null): AgentUse[] {
  const [agents, setAgents] = useState<AgentUse[]>([]);
  const seq = useRef(0);
  useEffect(() => {
    // Another project's agents never show under this one.
    seq.current++;
    setAgents((a) => (a.length === 0 ? a : []));
    if (!projectPath) return;
    let alive = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let unlisten: (() => void) | undefined;
    const refresh = async () => {
      const mine = ++seq.current;
      try {
        const next = await sharedMemory.agentUse(projectPath);
        if (alive && mine === seq.current) setAgents(next ?? []);
      } catch {
        // A failed read keeps the last answer.
      }
    };
    const soon = () => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => void refresh(), DEBOUNCE_MS);
    };
    void refresh();
    listen(MEMORY_CHANGED_EVENT, soon)
      .then((u) => {
        if (alive) unlisten = u;
        else u();
      })
      .catch(() => {
        // No Tauri runtime: focus still refreshes it.
      });
    window.addEventListener("focus", soon);
    return () => {
      alive = false;
      if (timer) clearTimeout(timer);
      unlisten?.();
      window.removeEventListener("focus", soon);
    };
  }, [projectPath]);
  return agents;
}
