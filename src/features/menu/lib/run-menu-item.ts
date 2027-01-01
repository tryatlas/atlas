import { useKeybindingsStore } from "@/features/keybindings/stores/keybindings-store";
import { evaluateWhen } from "@/features/keybindings/lib/when";
import { liveWhenContext } from "@/features/keybindings/lib/when-context";
import { openUrl } from "@tauri-apps/plugin-opener";
import { runAction } from "@/features/keybindings/lib/action-registry";
import { isActionId } from "@/features/keybindings/lib/actions";
import { openSettingsSection } from "@/features/settings/lib/open-settings";
import { useFeedbackStore } from "@/features/feedback/stores/feedback-store";
import { DISCORD_URL, DOCS_URL, GITHUB_URL } from "@/lib/atlas-links";
import type { MenuCommandId } from "./menu-model";
import { track } from "@/features/telemetry/lib/track";

const COMMANDS: Record<MenuCommandId, () => void> = {
  "app.about": () => openSettingsSection("about"),
  "app.checkUpdates": () => openSettingsSection("updates", "check-updates"),
  "help.docs": () => void openUrl(DOCS_URL),
  "help.shortcuts": () => openSettingsSection("keybindings"),
  // The source tags the report; the rail's help menu sends the same one.
  "help.feedback": () => useFeedbackStore.getState().actions.openPanel("status-bar"),
  "help.github": () => void openUrl(GITHUB_URL),
  "help.discord": () => void openUrl(DISCORD_URL),
};

/**
 * Run a menu item by id: a keybinding action through `runAction`, exactly as
 * its chord would, or a menu-only command. Returns whether anything ran.
 */
export function runMenuItem(id: string): boolean {
  const ran = run(id);
  // Only an id that ran, so only one of Atlas's own: an action or a command.
  if (ran) track("menu_item_used", { item: id });
  return ran;
}

function run(id: string): boolean {
  if (isActionId(id)) {
    const binding = useKeybindingsStore.getState().resolved.byAction.get(id)?.[0];
    if (binding?.whenAst && !evaluateWhen(binding.whenAst, liveWhenContext())) return false;
    return runAction(id).ok;
  }
  const command = COMMANDS[id as MenuCommandId];
  if (!command) return false;
  command();
  return true;
}

export const MENU_COMMAND_IDS = Object.keys(COMMANDS);
