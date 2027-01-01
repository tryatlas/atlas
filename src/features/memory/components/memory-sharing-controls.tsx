// Shared Cross-Agent Memory — Memory-panel header controls.
//
// Two affordances, kept to the monochrome/hairline house style (see Atlas
// Design Principles): a Shared toggle pill (selected fill when on) and a settings
// popover holding the handoff-summarizer mode selector (Raw / Provider), the
// reused ProviderModelSelector when mode === provider, and the "sessions outside Atlas" switch (off by default; inert while Shared
// is off, since nothing is extracted then).

import { useEffect, useMemo, type KeyboardEvent } from "react";
import { Popover } from "@base-ui/react/popover";
import { Share2, SlidersHorizontal, FileText, Server, Check, type LucideIcon } from "lucide-react";
import { cn } from "@/lib/utils";
import { ProviderModelSelector } from "./provider-pickers";
import { Track, TrackSegment } from "./views/memory-chrome";
import { useByokStore } from "@/features/settings/stores/byok-store";
import { CHAT_PROVIDERS } from "@/features/settings/lib/providers";
import { useMemorySharingStore } from "../stores/memory-sharing-store";
import type { SummarizerMode } from "../lib/memory-sharing-api";
import { openSettingsSection } from "@/features/settings/lib/open-settings";
import {
  BACKLOG_NOTE,
  EXTERNAL_SESSIONS_HINT,
  EXTERNAL_SESSIONS_LABEL,
  EXTERNAL_SESSIONS_NEEDS_SHARING,
  EXTRACTION_NOTE,
  HANDOFF_HINT,
  NEEDS_PROVIDER_KEY,
  RAW_HINT,
  pausedNote,
} from "../lib/memory-sharing-copy";
import { Button, Hint, IconButton, Switch } from "@tryatlas/design";

export function MemorySharingControls({ projectPath }: { projectPath: string | null }) {
  const enabled = useMemorySharingStore((s) => s.enabled);
  const pref = useMemorySharingStore((s) => s.pref);
  const fromExternalSessions = useMemorySharingStore((s) => s.fromExternalSessions);
  const paused = useMemorySharingStore((s) => s.paused);
  const { load, setEnabled, setFromExternalSessions, setPref, refreshPaused } =
    useMemorySharingStore((s) => s.actions);

  const byokKeys = useByokStore((s) => s.keys);
  const byokLoaded = useByokStore((s) => s.loaded);
  const loadByok = useByokStore((s) => s.actions).load;

  useEffect(() => {
    if (projectPath) void load(projectPath);
  }, [projectPath, load]);

  useEffect(() => {
    if (!byokLoaded) void loadByok();
  }, [byokLoaded, loadByok]);

  const configured = useMemo(
    () =>
      CHAT_PROVIDERS.filter((p) => !!byokKeys[p.id]).map((p) => ({
        id: p.id,
        name: p.name,
      })),
    [byokKeys],
  );
  const providerReady = configured.length > 0;

  const setMode = (mode: SummarizerMode) => void setPref({ ...pref, mode });

  // The mode row is a radio group: one Tab stop (the chosen mode, or Raw when
  // the chosen one is unavailable), and the arrows move between the modes
  // that can be chosen, choosing as they go.
  const choosable: SummarizerMode[] = providerReady ? ["raw", "provider"] : ["raw"];
  const modeTabStop: SummarizerMode = choosable.includes(pref.mode) ? pref.mode : "raw";
  const onModeKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const at = choosable.indexOf(modeTabStop);
    let next: number | null = null;
    if (e.key === "ArrowRight" || e.key === "ArrowDown") next = (at + 1) % choosable.length;
    else if (e.key === "ArrowLeft" || e.key === "ArrowUp")
      next = (at - 1 + choosable.length) % choosable.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = choosable.length - 1;
    if (next === null) return;
    e.preventDefault();
    const mode = choosable[next];
    if (mode !== pref.mode) setMode(mode);
    e.currentTarget.querySelector<HTMLElement>(`[data-mode="${mode}"]`)?.focus();
  };

  return (
    <div className="flex items-center gap-1">
      {/* Shared toggle — the Usage facet pill's on/off reading: a stronger
          hairline and the selected fill when on, a quiet outline when off. */}
      <button
        type="button"
        onClick={() => void setEnabled(!enabled)}
        title={
          enabled
            ? "Shared memory ON — served to agents as the atlas_memory tools"
            : "Shared memory OFF"
        }
        className={cn(
          "flex h-control-sm cursor-pointer items-center gap-1 rounded-full border px-2 text-2xs font-medium",
          "transition-colors duration-fast ease-out-strong",
          enabled
            ? "border-border-strong bg-element-selected text-foreground"
            : "border-border text-muted-foreground hover:bg-element-hover hover:text-foreground",
        )}
      >
        <Share2 size={11} />
        Shared
      </button>

      {/* Summarizer settings popover */}
      <Popover.Root onOpenChange={(open) => open && void refreshPaused()}>
        <Hint label="Memory sharing settings">
          <Popover.Trigger
            render={
              <IconButton
                icon={SlidersHorizontal}
                label="Memory sharing settings"
                variant="hairline"
                shape="round"
                size="sm"
              />
            }
          />
        </Hint>
        <Popover.Portal>
          <Popover.Positioner className="z-popover" align="end" side="bottom" sideOffset={6}>
            <Popover.Popup className="w-[300px] origin-[var(--transform-origin)] rounded-lg border border-border bg-popover p-3 shadow-md data-closed:animate-scale-out data-open:animate-scale-in">
              <div className="eyebrow mb-2">Recent-session handoff</div>
              <p className="mb-2.5 text-xs leading-snug text-muted-foreground">{HANDOFF_HINT}</p>

              <Track
                role="radiogroup"
                aria-label="Handoff summarizer"
                onKeyDown={onModeKeyDown}
                className="inline-flex w-fit"
              >
                <ModeSeg
                  mode="raw"
                  active={pref.mode === "raw"}
                  tabStop={modeTabStop === "raw"}
                  label="Raw"
                  icon={FileText}
                  enabled
                  onClick={() => setMode("raw")}
                />
                <ModeSeg
                  mode="provider"
                  active={pref.mode === "provider"}
                  tabStop={modeTabStop === "provider"}
                  label="Provider"
                  icon={Server}
                  enabled={providerReady}
                  onClick={() => setMode("provider")}
                />
              </Track>

              {byokLoaded && !providerReady && (
                <div className="mt-2.5 flex flex-col items-start gap-1.5">
                  <p className="text-xs text-muted-foreground">{NEEDS_PROVIDER_KEY}</p>
                  <Button variant="outline" size="xs" onClick={() => openSettingsSection("agents")}>
                    Add a provider key
                  </Button>
                </div>
              )}

              {pref.mode === "provider" && providerReady && (
                <>
                  <div className="mt-3 flex flex-wrap items-center gap-1.5">
                    <ProviderModelSelector
                      configured={configured}
                      provider={pref.provider}
                      model={pref.model}
                      onProvider={(provider) => void setPref({ ...pref, provider, model: "" })}
                      onModel={(model) => void setPref({ ...pref, model })}
                    />
                  </div>
                  <p className="mt-2 text-xs text-muted-foreground">{BACKLOG_NOTE}</p>
                </>
              )}

              {paused && (
                <p role="status" className="mt-2.5 text-xs text-warning">
                  {pausedNote(paused)}
                </p>
              )}

              {pref.mode === "raw" && (
                <p className="mt-2.5 text-xs text-muted-foreground">{RAW_HINT}</p>
              )}

              <p className="mt-2.5 text-xs text-muted-foreground">{EXTRACTION_NOTE}</p>

              <div className="mt-3 border-t border-border-subtle pt-3">
                <div className="flex items-start justify-between gap-3">
                  <div className={cn(!enabled && "opacity-50")}>
                    <p className="label">{EXTERNAL_SESSIONS_LABEL}</p>
                    <p className="mt-0.5 text-xs leading-snug text-muted-foreground">
                      {EXTERNAL_SESSIONS_HINT}
                    </p>
                    {!enabled && (
                      <p className="mt-1 text-xs text-muted-foreground">
                        {EXTERNAL_SESSIONS_NEEDS_SHARING}
                      </p>
                    )}
                  </div>
                  <Switch
                    aria-label={EXTERNAL_SESSIONS_LABEL}
                    checked={fromExternalSessions}
                    disabled={!enabled}
                    onCheckedChange={(on) => void setFromExternalSessions(on)}
                  />
                </div>
              </div>
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
    </div>
  );
}

function ModeSeg({
  mode,
  active,
  tabStop,
  label,
  icon: Icon,
  enabled,
  onClick,
}: {
  mode: SummarizerMode;
  active: boolean;
  tabStop: boolean;
  label: string;
  icon: LucideIcon;
  enabled: boolean;
  onClick: () => void;
}) {
  return (
    <TrackSegment
      role="radio"
      aria-checked={active}
      data-mode={mode}
      tabIndex={tabStop ? 0 : -1}
      active={active}
      disabled={!enabled}
      onClick={() => enabled && onClick()}
      title={enabled ? label : `${label} (add a provider key first)`}
    >
      <Icon size={11} />
      {label}
      {active && <Check size={10} className="text-foreground" />}
    </TrackSegment>
  );
}
