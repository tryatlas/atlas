// The settings on the Agents page that are registry keys: the ones that apply
// to every agent, under the card.

import { useEffect } from "react";
import { toast } from "sonner";
import { useSettingsStore } from "../../stores/settings-store";
import { useModelPricingStore } from "../../stores/model-pricing-store";
import { SettingSwitch } from "../layout/setting-controls";
import { SettingsGroup, SettingsRow, SettingsSection } from "../layout/settings-layout";
import { Button } from "@tryatlas/design";

/** Under the card: what applies to every agent. */
export function AllAgentsSection() {
  const favorites = useSettingsStore((s) => s.settings.favoriteModels);
  const { updateSettings } = useSettingsStore((s) => s.actions);
  return (
    <SettingsSection title="All agents">
      <SettingsGroup>
        <SettingsRow
          setting="agentCodeTools"
          description="Grep, find files, symbols, callers and search by meaning, in-process, respecting .gitignore and never reading secrets such as .env. Off: agents use their own tools."
          control={<SettingSwitch setting="agentCodeTools" />}
        />
        <SettingsRow
          setting="favoriteModels"
          status={
            favorites.length === 0
              ? "None starred yet. Star a model in the composer's model picker."
              : `${favorites.length} starred. Each agent's own are listed in its settings above.`
          }
          noReset
          control={
            favorites.length > 0 ? (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => void updateSettings({ favoriteModels: [] })}
              >
                Clear all
              </Button>
            ) : undefined
          }
        />
        <ModelPricingRow />
      </SettingsGroup>
    </SettingsSection>
  );
}

function ModelPricingRow() {
  const prices = useModelPricingStore((s) => s.prices);
  const loading = useModelPricingStore((s) => s.loading);
  const { load, refresh } = useModelPricingStore((s) => s.actions);
  useEffect(() => {
    void load();
  }, [load]);
  const count = Object.keys(prices).filter((key) => key.includes("/")).length;
  const update = async () => {
    if (!(await refresh())) {
      toast.error("Could not update model pricing. Cached prices are still available.");
      return;
    }
    const n = Object.keys(useModelPricingStore.getState().prices).filter((key) =>
      key.includes("/"),
    ).length;
    toast.success(`Model pricing updated: ${n} models`);
  };
  return (
    <SettingsRow
      anchor="model-pricing"
      title="Model pricing"
      description="Per-model prices from models.dev, shown in the model picker. Refreshed on launch."
      status={count > 0 ? `${count} models priced.` : "Not fetched yet."}
      control={
        <Button variant="outline" size="sm" disabled={loading} onClick={() => void update()}>
          {loading ? "Updating…" : "Update"}
        </Button>
      }
    />
  );
}
