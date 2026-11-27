import { expect } from "@playwright/test";
import { create, frames, input, login, state, test } from "./harness";

test("local schedules can be edited, run and deleted while history remains", async ({
  page,
  soda,
}) => {
  test.setTimeout(60_000);
  await page.setViewportSize({ width: 390, height: 844 });
  await login(page, soda);
  await create(page, soda);
  const workspace = (await state(page, soda)).snapshot.workspaces[0]!.id;
  const peer = await page.context().newPage();
  const peerWire = frames(peer);
  await peer.goto(soda.url);
  await expect(peer.locator(".connection")).toHaveText("接続済み");
  await peer.getByRole("button", { name: "処理の予約", exact: true }).click();
  const peerDialog = peer.getByRole("dialog", {
    name: "処理の予約",
    exact: true,
  });
  await expect
    .poll(() =>
      peerWire.sent.some((frame) => frame.method === "schedules_subscribe"),
    )
    .toBe(true);
  const wire = frames(page);
  const opener = page.getByRole("button", { name: "処理の予約", exact: true });
  await opener.click();
  const dialog = page.getByRole("dialog", { name: "処理の予約", exact: true });
  await expect(
    dialog.getByRole("heading", { name: "処理の予約" }),
  ).toBeFocused();
  await dialog.getByRole("button", { name: "予約を登録" }).click();
  await dialog.getByLabel("名前", { exact: true }).fill("画面からの予約");
  await dialog.getByLabel("実行内容").selectOption("command");
  await expect(
    dialog
      .getByLabel("実行先ワークスペース")
      .locator(`option[value="${workspace}"]`),
  ).toBeAttached();
  await dialog.getByLabel("実行先ワークスペース").selectOption(workspace);
  await dialog
    .getByLabel("コマンド", { exact: true })
    .fill("printf scheduled-output");
  await dialog.getByRole("button", { name: "予約を保存" }).click();
  const row = dialog
    .locator("[data-schedule-id]")
    .filter({ hasText: "画面からの予約" });
  await expect(row).toBeVisible();
  await expect(
    peerDialog
      .locator("[data-schedule-id]")
      .filter({ hasText: "画面からの予約" }),
  ).toBeVisible();
  await expect.poll(() => peerWire.received.some(frame => frame.event === "schedules_changed")).toBe(true);
  await row.getByRole("button", { name: "今すぐ実行" }).click();
  const run = dialog
    .locator("[data-run-id]")
    .filter({ hasText: "画面からの予約" });
  await expect(run).toContainText("成功");
  await expect(run).toContainText("scheduled-output");
  const runId = await run.getAttribute("data-run-id");
  expect(runId).toBeTruthy();
  await row.getByRole("button", { name: "編集" }).click();
  await dialog.getByLabel("名前", { exact: true }).fill("変更済みの予約");
  await dialog
    .getByLabel("コマンド", { exact: true })
    .fill("printf changed-output");
  await dialog.getByRole("button", { name: "予約を保存" }).click();
  const edited = dialog
    .locator("[data-schedule-id]")
    .filter({ hasText: "変更済みの予約" });
  await expect(edited).toBeVisible();
  await expect(
    peerDialog
      .locator("[data-schedule-id]")
      .filter({ hasText: "変更済みの予約" }),
  ).toBeVisible();
  await expect(
    peerDialog
      .locator("[data-schedule-id]")
      .filter({ hasText: "画面からの予約" }),
  ).toHaveCount(0);
  await edited.getByRole("button", { name: "削除", exact: true }).click();
  await dialog.getByRole("button", { name: "削除を確定" }).click();
  await expect(edited).toHaveCount(0);
  await expect(peerDialog.locator("[data-schedule-id]")).toHaveCount(0);
  await expect(run).toContainText("画面からの予約");
  await expect(run).toContainText("printf scheduled-output");
  await dialog.getByRole("button", { name: "閉じる", exact: true }).click();
  await expect(opener).toBeFocused();
  expect(wire.bytes().length).toBe(0);
  await input(page).focus();
  await input(page).pressSequentially("echo SCHEDULE_RETURN");
  await input(page).press("Enter");
  await expect(
    page.locator(".pane-surface[data-active=true] .xterm-accessibility-tree"),
  ).toContainText("SCHEDULE_RETURN");
  await peer.close();
  await soda.stop();
  await soda.start();
  await page.goto(soda.url);
  await expect(page.locator(".connection")).toHaveText("接続済み");
  await page.getByRole("button", { name: "処理の予約", exact: true }).click();
  const restored = page.getByRole("dialog", {
    name: "処理の予約",
    exact: true,
  });
  const restoredRun = restored.locator(`[data-run-id="${runId}"]`);
  await expect(restoredRun).toContainText("画面からの予約");
  await expect(restoredRun).toContainText("printf scheduled-output");
  await expect(restoredRun).toContainText("scheduled-output");
  await expect(restoredRun).toContainText("成功");
  await expect(restored.locator("[data-schedule-id]")).toHaveCount(0);
});

test("a disconnected in-flight save reports an unknown outcome without resending", async ({
  page,
  soda,
}) => {
  test.setTimeout(60_000);
  let disconnect: (() => void) | undefined;
  await page.routeWebSocket("**/api/v1/ws", (socket) => {
    socket.connectToServer();
    disconnect = () => socket.close({ code: 1001, reason: "test reconnect" });
  });
  let release!: () => void;
  let accepted!: () => void;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  const saved = new Promise<void>((resolve) => {
    accepted = resolve;
  });
  let writes = 0;
  await page.route("**/api/v1/schedules", async (route) => {
    if (route.request().method() !== "POST") {
      await route.continue();
      return;
    }
    writes++;
    const response = await route.fetch();
    expect(response.status()).toBe(201);
    accepted();
    await held;
    try {
      await route.fulfill({ response });
    } catch {
      /* The disconnected request may be cancelled. */
    }
  });
  try {
    await login(page, soda);
    await create(page, soda);
    const workspace = (await state(page, soda)).snapshot.workspaces[0]!.id;
    await page.getByRole("button", { name: "処理の予約", exact: true }).click();
    const dialog = page.getByRole("dialog", {
      name: "処理の予約",
      exact: true,
    });
    await dialog.getByRole("button", { name: "予約を登録" }).click();
    await dialog.getByLabel("名前", { exact: true }).fill("接続切替の予約");
    await dialog.getByLabel("実行内容").selectOption("command");
    await expect(
      dialog
        .getByLabel("実行先ワークスペース")
        .locator(`option[value="${workspace}"]`),
    ).toBeAttached();
    await dialog.getByLabel("実行先ワークスペース").selectOption(workspace);
    await dialog
      .getByLabel("コマンド", { exact: true })
      .fill("printf retained");
    await dialog.getByRole("button", { name: "予約を保存" }).click();
    await saved;
    disconnect!();
    await expect(
      dialog
        .getByRole("alert")
        .filter({ hasText: "受付結果を確認できませんでした" }),
    ).toBeVisible();
    release();
    await expect(page.locator(".connection")).toHaveText("接続済み");
    await expect(
      dialog
        .locator("[data-schedule-id]")
        .filter({ hasText: "接続切替の予約" }),
    ).toBeVisible();
    expect(writes).toBe(1);
  } finally {
    release();
  }
});

test("a finished run with its response lost is not repeated on reconnect", async ({
  page,
  soda,
}) => {
  test.setTimeout(60_000);
  let disconnect: (() => void) | undefined;
  await page.routeWebSocket("**/api/v1/ws", (socket) => {
    socket.connectToServer();
    disconnect = () => socket.close({ code: 1001, reason: "test reconnect" });
  });
  let release!: () => void;
  let accept!: (id: string) => void;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  const accepted = new Promise<string>((resolve) => {
    accept = resolve;
  });
  let runPosts = 0;
  await page.route("**/api/v1/schedules/*/run", async (route) => {
    if (route.request().method() !== "POST") {
      await route.continue();
      return;
    }
    runPosts++;
    const response = await route.fetch();
    expect(response.status()).toBe(202);
    const receipt = (await response.json()) as { id: string };
    accept(receipt.id);
    await held;
    try {
      await route.fulfill({ response });
    } catch {
      /* The disconnected request may be cancelled. */
    }
  });
  try {
    await login(page, soda);
    await create(page, soda);
    const workspace = (await state(page, soda)).snapshot.workspaces[0]!.id;
    await page.getByRole("button", { name: "処理の予約", exact: true }).click();
    const dialog = page.getByRole("dialog", {
      name: "処理の予約",
      exact: true,
    });
    await dialog.getByRole("button", { name: "予約を登録" }).click();
    await dialog.getByLabel("名前", { exact: true }).fill("応答切断の実行");
    await dialog.getByLabel("実行内容").selectOption("command");
    await expect(
      dialog
        .getByLabel("実行先ワークスペース")
        .locator(`option[value="${workspace}"]`),
    ).toBeAttached();
    await dialog.getByLabel("実行先ワークスペース").selectOption(workspace);
    await dialog
      .getByLabel("コマンド", { exact: true })
      .fill("printf one-run-output");
    await dialog.getByRole("button", { name: "予約を保存" }).click();
    const job = dialog
      .locator("[data-schedule-id]")
      .filter({ hasText: "応答切断の実行" });
    await expect(job).toBeVisible();
    const jobId = await job.getAttribute("data-schedule-id");
    await job.getByRole("button", { name: "今すぐ実行" }).click();
    const runId = await accepted;
    await expect
      .poll(async () => {
        const response = await page.request.get(soda.url + "/api/v1/schedules");
        expect(response.status()).toBe(200);
        const document = (await response.json()) as {
          runs: { id: string; state: { phase: string } }[];
        };
        return document.runs.find((run) => run.id === runId)?.state.phase;
      })
      .toBe("finished");
    disconnect!();
    await expect(
      dialog
        .getByRole("alert")
        .filter({ hasText: "受付結果を確認できませんでした" }),
    ).toBeVisible();
    await expect(page.locator(".connection")).toHaveText("接続済み");
    release();
    const visibleRun = dialog.locator(`[data-run-id="${runId}"]`);
    await expect(visibleRun).toContainText("成功");
    await expect(visibleRun).toContainText("one-run-output");
    const response = await page.request.get(soda.url + "/api/v1/schedules");
    const document = (await response.json()) as {
      runs: { id: string; job_id: string }[];
    };
    expect(
      document.runs.filter((run) => run.job_id === jobId).map((run) => run.id),
    ).toEqual([runId]);
    expect(runPosts).toBe(1);
  } finally {
    release();
  }
});
