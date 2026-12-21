// @vitest-environment happy-dom
import { afterEach, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ProviderModelPills } from "./provider-model-pills";
import { useByokStore } from "../../settings/stores/byok-store";
import { loadNativeModelPref } from "../lib/native-model-pref";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: async (command: string) =>
    command === "modelchat_models" ? [{ id: "openai.gpt-oss-20b-1:0" }] : {},
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

afterEach(() => {
  cleanup();
  localStorage.clear();
});

it("restores a custom Bedrock profile in a fresh composer under IAM", async () => {
  const id =
    "converse/arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/abc123def456";
  useByokStore.setState({
    loaded: true,
    keys: {
      bedrock: { provider: "bedrock", envVar: "ATLAS_BEDROCK_USE_AWS_CREDENTIALS", last4: "" },
    },
  });
  const onModel = vi.fn();
  const props = {
    provider: "bedrock",
    model: "openai.gpt-oss-20b-1:0",
    onProvider: vi.fn(),
    onModel,
  };
  render(<ProviderModelPills {...props} />);
  await userEvent.click(await screen.findByText(props.model));
  await userEvent.type(await screen.findByPlaceholderText(/Search models/), id);
  expect(onModel).not.toHaveBeenCalled();
  await userEvent.click(await screen.findByRole("button", { name: "Use " + id }));
  expect(loadNativeModelPref()).toEqual({ provider: "bedrock", model: id });
  cleanup();
  onModel.mockClear();
  render(<ProviderModelPills {...props} model="" />);
  await waitFor(() => expect(onModel).toHaveBeenCalledWith(id));
});
