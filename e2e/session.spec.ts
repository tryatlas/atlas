// Sessions: reopening one from the sidebar, reading what it says, and writing
// to the agent.
//
// Northwind, not the default scenario: its history rows reopen with their
// recorded transcripts (the default scenario's resume without history).

import { composer, expect, mod, openScenario, sidebar, test } from "./fixtures";

test("an open chat offers an agent added in Settings", async ({ page }) => {
  await openScenario(page, "default");
  const picker = page.getByTitle(/pick an agent and model/);
  const agents = page.getByRole("toolbar", { name: "Agents" });
  const codex = agents.getByRole("button", { name: "Codex" });
  await composer(page).click();
  await picker.click();
  await expect(agents).toBeVisible();
  await expect(codex).toBeHidden();
  await page.keyboard.press("Escape");

  await page.keyboard.press(`${await mod(page)}+,`);
  const sections = page.getByRole("navigation", { name: "Settings sections" });
  await sections.getByRole("button", { name: "Agents" }).click();
  await page.getByRole("button", { name: /^Codex/ }).click();
  await page.getByRole("button", { name: "Add Codex" }).click();
  await expect(page.getByRole("switch", { name: "Enable Codex" })).toBeChecked();
  await sections.getByRole("button", { name: "Back to the workspace" }).click();

  await composer(page).click();
  await picker.click();
  await expect(agents).toBeVisible();
  await expect(codex).toBeVisible();
});

test("opens a session from the sidebar and reads its transcript", async ({ page }) => {
  await openScenario(page, "northwind");

  // `force`: the row's button is an empty layer under its content (see
  // `RowPressTarget`), so the title is what a pointer lands on, and its click
  // bubbles to the same handler. Playwright would wait forever for the button
  // to be the topmost element.
  await sidebar(page)
    .getByRole("button", { name: /^Move discount code validation to the server/ })
    .click({ force: true });

  await expect(
    // The switcher truncates a long title, so match its start.
    page.getByRole("button", { name: /^Session: Move discount code validation/ }),
  ).toBeVisible();
  // The prompt, then the agent's answer and what it changed.
  await expect(
    page
      .getByRole("paragraph")
      .filter({ hasText: /^Move discount code validation to the server: create/ }),
  ).toBeVisible();
  await expect(page.getByText("Discount codes are now checked on the server.")).toBeVisible();
  await expect(page.getByRole("tree", { name: "Changed files" })).toBeVisible();
});

test("types in the composer and sends to the agent", async ({ page }) => {
  await openScenario(page, "northwind");
  const send = page.getByRole("button", { name: "Send message" });

  await composer(page).click();
  await expect(send).toBeDisabled();
  await page.keyboard.type("Rename the retry helper");
  await expect(send).toBeEnabled();
  await page.keyboard.press("Enter");

  // The prompt lands in the transcript, the field clears, and the agent answers.
  await expect(
    page.getByRole("paragraph").filter({ hasText: /^Rename the retry helper$/ }),
  ).toBeVisible();
  await expect(composer(page)).toHaveText("");
  await expect(
    page.getByText(/Before I change anything for "Rename the retry helper"/),
  ).toBeVisible();
});

test("a transcript's markdown renders as structure", async ({ page }) => {
  await openScenario(page, "chat-markdown");

  // Tables, lists and fenced code reach the accessibility tree as such, not
  // as a flat run of text.
  await expect(page.getByRole("table").first()).toMatchAriaSnapshot(`
    - table:
      - rowgroup:
        - row "col value":
          - columnheader "col"
          - columnheader "value"
      - rowgroup:
        - row "a 1"
        - row "b 2"
  `);
  await expect(page.getByRole("button", { name: "Copy code" }).first()).toBeVisible();
});

test("a seeded scenario opens on its conversation and raises its scripted prompt", async ({
  page,
}) => {
  // The scenario's transcript is a stored session the mock opens in the first
  // chat tab (`boot-session.ts`), and its script then plays a live turn and a
  // permission request into that session. Neither appears when the tab has no
  // session, which is the state the app itself boots a chat in.
  await openScenario(page, "chat-tools");

  await expect(
    page
      .getByRole("paragraph")
      .filter({ hasText: /^Add a disabled state to the Button component/ }),
  ).toBeVisible();
  const card = page.getByTestId("permission-card");
  await expect(card).toBeVisible({ timeout: 30_000 });
  // The command in the second option must not spill over the one-time approval.
  const always = card.getByRole("button", { name: /don't ask again for commands/ });
  expect(await always.evaluate((button) => button.scrollHeight - button.clientHeight)).toBe(0);
  const once = card.getByRole("button", { name: "1 Yes ↵", exact: true });
  // Let the composer collapse on blur before Playwright aims at the button's center.
  await once.focus();
  await once.click();
  const decision = await page.evaluate(
    () =>
      window.__atlasMock?.calls().find((call) => call.cmd === "agents_respond_permission")?.args
        ?.decision,
  );
  expect(decision).toMatchObject({ option_id: "allow_once" });
});

test("a new chat starts no agent session until the user writes", async ({ page }) => {
  await openScenario(page, "northwind");
  const started = () =>
    page.evaluate(
      () =>
        (window as unknown as { __atlasMock: { calls: () => { cmd: string }[] } }).__atlasMock
          .calls()
          .filter((call) => call.cmd === "agents_new_session").length,
    );

  await page.getByRole("button", { name: /Switch session/ }).click();
  await page.getByRole("menu").getByRole("button", { name: "New session", exact: true }).click();
  await expect(composer(page)).toBeFocused();
  await expect(composer(page)).toHaveText("");
  // Shown and focused is not asked for: an agent that keeps every session it
  // opens would list one empty session per launch.
  await page.waitForTimeout(1_500);
  expect(await started()).toBe(0);

  await page.keyboard.type("h");
  await expect.poll(started).toBe(1);
});

test("a fresh install suggests agents, and installing one starts the chat on it", async ({
  page,
}) => {
  await openScenario(page, "no-agents");

  await expect(page.getByRole("heading", { name: "Add an agent to start" })).toBeVisible();
  const suggested = page.getByRole("list", { name: "Suggested agents" });
  await suggested.getByRole("button", { name: "Install Claude Code" }).click();

  // The chat is on the new agent: the ordinary empty state, a live composer.
  await expect(page.getByRole("heading", { name: "What are we building?" })).toBeVisible();
  await composer(page).click();
  await page.keyboard.type("Hello");
  await expect(page.getByRole("button", { name: "Send message" })).toBeEnabled();
});

test("the plan review's bypass choice holds both of its lines", async ({ page }) => {
  await openScenario(page, "chat-tools");
  // The scenario's own prompt first: the plan review queues behind it.
  const card = page.getByTestId("permission-card");
  await expect(card).toBeVisible({ timeout: 30_000 });
  const once = card.getByRole("button", { name: "1 Yes ↵", exact: true });
  await once.focus();
  await once.click();
  await page.evaluate(() => void window.__atlasMock?.actions.requestPermissionPlan());

  const bypass = page
    .getByTestId("plan-review")
    .getByRole("button", { name: /Yes, and bypass permissions/ });
  await expect(bypass).toBeVisible();
  // Its label is two lines by design, in a button whose size fixes a height:
  // the second line must be inside it, not over whatever follows.
  expect(await bypass.evaluate((button) => button.scrollHeight - button.clientHeight)).toBe(0);
});
