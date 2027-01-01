import { useSettingsStore } from "../../stores/settings-store";
import {
  SettingsGroup,
  SettingsPage,
  SettingsRow,
  SettingsSection,
} from "../layout/settings-layout";
import { useAgentRegistryStore } from "@/features/agents/stores/agent-registry-store";
import { SettingSelect, SettingStepper, SettingSwitch } from "../layout/setting-controls";
import { useScopedSetting } from "../../lib/use-scoped-setting";
import { useSettingName } from "../layout/setting-row-title";
import { Switch, Select } from "@tryatlas/design";
import { ModelPriceOverridesSection } from "./model-price-overrides";

const SIDEBAR_SORTS = [
  { value: "recent", label: "Latest activity" },
  { value: "created", label: "Date started" },
] as const;

const SWITCH_OPTIONS = [
  {
    value: "reset",
    label: "Start over",
    description: "Switch in place with a clean chat.",
  },
  {
    value: "new-tab",
    label: "New tab",
    description: "Keep the conversation and open the new agent beside it.",
  },
  {
    value: "handoff",
    label: "Hand off",
    description: "Switch in place and pass the conversation along with your next message.",
  },
] as const;

export function ChatPage() {
  const settings = useSettingsStore((s) => s.settings);
  const { updateSettings } = useSettingsStore((s) => s.actions);

  return (
    <SettingsPage
      scopeable
      title="Sessions"
      description="New sessions, the composer, layout, and switching agents."
    >
      <SettingsSection title="New sessions">
        <SettingsGroup>
          <SettingsRow
            setting="newSessionUsesLastAgent"
            control={<SettingSwitch setting="newSessionUsesLastAgent" />}
          />
          <SettingsRow
            setting="defaultAgent"
            description="The agent a new session starts with when it isn't the last one you picked. Until it's installed, sessions start with the first agent you have."
            control={<DefaultAgentSelect />}
          />
        </SettingsGroup>
      </SettingsSection>

      <SettingsSection title="Running sessions">
        <SettingsGroup>
          <SettingsRow
            setting="continueSessionsAfterRestart"
            control={<SettingSwitch setting="continueSessionsAfterRestart" />}
          />
        </SettingsGroup>
      </SettingsSection>

      <SettingsSection title="Layout">
        <SettingsGroup>
          <SettingsRow
            setting="sidebarSort"
            control={<SettingSelect setting="sidebarSort" options={SIDEBAR_SORTS} />}
          />
          <SettingsRow
            setting="autoSettleAfterDays"
            control={<SettingStepper setting="autoSettleAfterDays" unit="d" zeroLabel="Off" />}
          />
        </SettingsGroup>
      </SettingsSection>

      <SettingsSection title="Composer">
        <SettingsGroup>
          <SettingsRow setting="enterToSend" control={<SettingSwitch setting="enterToSend" />} />
        </SettingsGroup>
      </SettingsSection>

      <SettingsSection title="Conversation">
        <SettingsGroup>
          <SettingsRow
            setting="adaptiveSuggestions"
            description="After each turn, the agent suggests two or three follow-ups as chips. They come from its own session, with no extra API key."
            control={
              <Switch
                checked={settings.adaptiveSuggestions !== "off"}
                aria-label="Next-step suggestions"
                onCheckedChange={(on) =>
                  void updateSettings({ adaptiveSuggestions: on ? "agent" : "off" })
                }
              />
            }
          />
        </SettingsGroup>
      </SettingsSection>

      <SettingsSection
        title="Switching agents"
        description="Every conversation stays in your history, whichever you pick."
      >
        <SettingsGroup>
          <SettingsRow
            setting="agentSwitchBehavior"
            control={<SettingSelect setting="agentSwitchBehavior" options={SWITCH_OPTIONS} />}
          />
          <SettingsRow
            setting="rememberBeforeSwitch"
            description="The agent you leave is sent /remember and saves what it learned to shared memory first. Costs one turn; you can switch right away from the notice."
            control={<SettingSwitch setting="rememberBeforeSwitch" />}
          />
        </SettingsGroup>
      </SettingsSection>
      <ModelPriceOverridesSection />
    </SettingsPage>
  );
}

/** Every installed agent, or whichever comes first. A saved id that is no longer
 *  installed stays listed, marked, so the select still shows what the file says. */
function DefaultAgentSelect() {
  const scoped = useScopedSetting("defaultAgent");
  const name = useSettingName("defaultAgent");
  // The primitive signature, not the arrays: see the store's header.
  useAgentRegistryStore((s) => s.signature);
  const catalog = useAgentRegistryStore.getState().catalog;
  const options = [
    { value: "", label: "First installed agent" },
    ...catalog
      .filter((entry) => entry.installed)
      .map((entry) => ({ value: entry.agentType, label: entry.name })),
  ];
  if (!options.some((option) => option.value === scoped.value)) {
    options.push({ value: scoped.value, label: `${scoped.value} (not installed)` });
  }
  return (
    <Select
      value={scoped.value}
      options={options}
      disabled={scoped.globalOnly}
      aria-label={name}
      onValueChange={(next) => scoped.set(next)}
    />
  );
}
