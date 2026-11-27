import { expect, type Page } from "@playwright/test";
import { chmod, mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { projectChange } from "./work-inspection-harness";
import {
  activePane,
  create,
  frames,
  input,
  login,
  state,
  test,
  type Harness,
} from "./harness";

test("past sessions search and resume into the verified child", async ({
  page,
  soda,
}) => {
  test.setTimeout(60_000);
  const home = join(soda.directory, "history-home");
  const records = join(home, ".claude/projects/isolated");
  const bin = join(home, "bin"),
    prior = join(soda.directory, "prior");
  await Promise.all([
    mkdir(records, { recursive: true }),
    mkdir(bin, { recursive: true }),
    mkdir(prior),
  ]);
  await writeFile(
    join(records, "native-history-id.jsonl"),
    JSON.stringify({
      sessionId: "native-history-id",
      cwd: prior,
      message: { role: "user", content: "HISTORY_BROWSER_TITLE" },
    }) + "\n",
  );
  const engine = join(bin, "claude");
  await writeFile(
    engine,
    `#!/usr/bin/python3\nimport json, os, sys\nfrom pathlib import Path\nPath('resume-receipt.json').write_text(json.dumps({'cwd': os.getcwd(), 'args': sys.argv[1:], 'pane': os.environ['SODA_PANE_ID'], 'run': os.environ['SODA_PANE_RUN_ID']}))\nos.execv('/bin/cat', ['cat'])\n`,
  );
  await chmod(engine, 0o700);
  await soda.stop();
  await soda.start({
    ...process.env,
    HOME: home,
    PATH: `${bin}:/usr/bin:/bin`,
    TMPDIR: soda.directory,
    LANG: "C.UTF-8",
  } as Record<string, string>);
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  const before = await state(page, soda),
    workspace = before.snapshot.workspaces[0]!.id;
  const source = await activePane(page).getAttribute("data-pane-id");
  await page
    .getByRole("button", { name: "セッション履歴", exact: true })
    .click();
  const dialog = page.getByRole("dialog", {
    name: "セッション履歴",
    exact: true,
  });
  await expect(
    dialog.getByRole("heading", { name: "セッション履歴" }),
  ).toBeFocused();
  await dialog.getByLabel("過去セッションを検索").fill("HISTORY_BROWSER_TITLE");
  await dialog.getByRole("button", { name: "検索・更新" }).click();
  await dialog.getByRole("button", { name: /HISTORY_BROWSER_TITLE/ }).click();
  await dialog.getByLabel("過去セッションを検索").fill("NO_MATCHING_SESSION");
  await dialog.getByRole("button", { name: "検索・更新" }).click();
  await expect(
    dialog.getByRole("button", { name: "別ペインで再開" }),
  ).toHaveCount(0);
  await expect(dialog.getByText("セッションはありません。")).toBeVisible();
  expect(
    wire.sent.filter((frame) => frame.method === "agent_resume"),
  ).toHaveLength(0);
  await dialog.getByLabel("過去セッションを検索").fill("HISTORY_BROWSER_TITLE");
  await dialog.getByRole("button", { name: "検索・更新" }).click();
  await dialog.getByRole("button", { name: /HISTORY_BROWSER_TITLE/ }).click();
  await dialog.getByRole("button", { name: "別ペインで再開" }).click();
  await expect(dialog).toHaveCount(0);
  const starts = wire.sent.filter((frame) => frame.method === "agent_resume");
  expect(starts).toHaveLength(1);
  expect(starts[0]!.params).toMatchObject({
    workspace_id: workspace,
    pane_id: source,
    kind: "claude",
    session_id: "native-history-id",
  });
  const response = wire.received.find((frame) => frame.id === starts[0]!.id)
    ?.result as {
    workspace_id: string;
    tab_id: string;
    pane_id: string;
    run_id: string;
  };
  await expect(activePane(page)).toHaveAttribute(
    "data-pane-id",
    response.pane_id,
  );
  await expect(input(page)).toBeFocused();
  await expect
    .poll(async () => {
      try {
        return JSON.parse(
          await readFile(join(soda.project, "resume-receipt.json"), "utf8"),
        );
      } catch {
        return null;
      }
    })
    .toEqual({
      cwd: soda.project,
      args: ["--resume", "native-history-id"],
      pane: response.pane_id,
      run: response.run_id,
    });
  await input(page).pressSequentially("CHILD_NORMAL_INPUT");
  await input(page).press("Enter");
  await expect(
    activePane(page).locator(".xterm-accessibility-tree"),
  ).toContainText("CHILD_NORMAL_INPUT");
});

const CODEX_ID = "c7bcbaf1-5ba4-4861-8d9d-d76fcb4a419d";
async function setupCodex(page: Page, soda: Harness) {
  const home = join(soda.directory, "codex-home"),
    prior = join(soda.directory, "prior-codex");
  const project = join(soda.directory, "assigned-project"),
    bin = join(home, "bin");
  const records = join(home, ".codex/sessions/2026/11/20");
  const receipts = join(soda.directory, "codex-receipts.jsonl");
  await Promise.all([
    mkdir(records, { recursive: true }),
    mkdir(bin, { recursive: true }),
    mkdir(prior),
    mkdir(project),
  ]);
  const record = [
    {
      type: "session_meta",
      payload: {
        id: CODEX_ID,
        cwd: prior,
        originator: "codex-tui",
        source: "cli",
      },
    },
    {
      type: "response_item",
      payload: {
        type: "message",
        role: "user",
        content: [{ type: "input_text", text: "CODEX_BROWSER_TITLE" }],
      },
    },
  ];
  await writeFile(
    join(records, `rollout-2026-11-20T00-00-00-${CODEX_ID}.jsonl`),
    record.map((value) => JSON.stringify(value)).join("\n") + "\n",
  );
  const engine = join(bin, "codex");
  await writeFile(
    engine,
    `#!/usr/bin/python3\nimport json, os, sys\nfrom pathlib import Path\nwith Path(${JSON.stringify(receipts)}).open('a') as f: f.write(json.dumps({'cwd': os.getcwd(), 'args': sys.argv[1:], 'pane': os.environ['SODA_PANE_ID'], 'run': os.environ['SODA_PANE_RUN_ID']}) + '\\n')\nos.execv('/bin/cat', ['cat'])\n`,
  );
  await chmod(engine, 0o700);
  await soda.stop();
  await soda.start({
    ...process.env,
    HOME: home,
    CODEX_HOME: join(home, ".codex"),
    PATH: `${bin}:/usr/bin:/bin`,
    TMPDIR: soda.directory,
    LANG: "C.UTF-8",
  } as Record<string, string>);
  await login(page, soda);
  await create(page, soda);
  return { project, prior, receipts };
}
async function readReceipts(
  path: string,
): Promise<{ cwd: string; args: string[]; pane: string; run: string }[]> {
  try {
    return (await readFile(path, "utf8"))
      .trim()
      .split("\n")
      .filter(Boolean)
      .map((line) => JSON.parse(line));
  } catch {
    return [];
  }
}
async function openCodex(page: Page) {
  await page
    .getByRole("button", { name: "セッション履歴", exact: true })
    .click();
  const dialog = page.getByRole("dialog", {
    name: "セッション履歴",
    exact: true,
  });
  await dialog.getByLabel("過去セッションを検索").fill("CODEX_BROWSER_TITLE");
  await dialog.getByRole("button", { name: "検索・更新" }).click();
  await dialog.getByRole("button", { name: /CODEX_BROWSER_TITLE/ }).click();
  return dialog;
}

test("Codex resumes in the configured project and accepts input", async ({
  page,
  soda,
}) => {
  test.setTimeout(60_000);
  const wire = frames(page);
  const { project, receipts } = await setupCodex(page, soda);
  const source = await activePane(page).getAttribute("data-pane-id");
  await page
    .getByRole("button", { name: "アプリ/ビュー", exact: true })
    .click();
  const apps = page.getByRole("dialog", { name: "アプリ/ビュー", exact: true });
  await apps
    .getByLabel("プロジェクトフォルダ（空欄で解除）", { exact: true })
    .fill(project);
  await apps
    .getByRole("button", { name: "プロジェクトの変更を確認", exact: true })
    .click();
  await apps
    .getByRole("button", { name: "確認した操作を実行", exact: true })
    .click();
  await expect(
    apps.getByText("ワークスペース:", { exact: false }),
  ).toContainText("プロジェクト: " + project);
  await apps.getByRole("button", { name: "閉じる", exact: true }).click();
  const dialog = await openCodex(page);
  await dialog.getByRole("button", { name: "別ペインで再開" }).click();
  await expect(dialog).toHaveCount(0);
  const starts = wire.sent.filter((frame) => frame.method === "agent_resume");
  expect(starts).toHaveLength(1);
  expect(starts[0]!.params).toMatchObject({
    pane_id: source,
    kind: "codex",
    session_id: CODEX_ID,
  });
  const child = wire.received.find((frame) => frame.id === starts[0]!.id)!
    .result as { pane_id: string; run_id: string };
  await expect(activePane(page)).toHaveAttribute("data-pane-id", child.pane_id);
  await expect(input(page)).toBeFocused();
  await expect
    .poll(() => readReceipts(receipts))
    .toEqual([
      {
        cwd: project,
        args: ["resume", CODEX_ID, "--cd", project],
        pane: child.pane_id,
        run: child.run_id,
      },
    ]);
  await input(page).pressSequentially("CODEX_RESUME_INPUT");
  await input(page).press("Enter");
  await expect(
    activePane(page).locator(".xterm-accessibility-tree"),
  ).toContainText("CODEX_RESUME_INPUT");
});

test("lost resume reply reports unknown and does not start again on reconnect", async ({
  page,
  soda,
}) => {
  test.setTimeout(60_000);
  let requestId = 0,
    starts = 0,
    lost = false;
  await page.routeWebSocket("**/api/v1/ws", (route) => {
    const server = route.connectToServer();
    route.onMessage((raw) => {
      const value = JSON.parse(String(raw));
      if (value.method === "agent_resume") {
        starts++;
        requestId = value.id;
      }
      server.send(raw);
    });
    server.onMessage((raw) => {
      const value = JSON.parse(String(raw));
      if (!lost && requestId && value.id === requestId && value.result) {
        lost = true;
        route.close({ code: 1012, reason: "test lost reply" });
        return;
      }
      route.send(raw);
    });
  });
  const { receipts } = await setupCodex(page, soda);
  const dialog = await openCodex(page);
  await dialog.getByRole("button", { name: "別ペインで再開" }).click();
  await expect.poll(() => lost).toBe(true);
  await expect(page.locator(".notice")).toContainText(
    "再開の結果を確認できませんでした",
  );
  await expect(page.locator(".connection")).toHaveText("接続済み");
  await expect.poll(async () => (await readReceipts(receipts)).length).toBe(1);
  await page
    .getByRole("button", { name: "セッション履歴", exact: true })
    .click();
  const reopened = page.getByRole("dialog", {
    name: "セッション履歴",
    exact: true,
  });
  await expect(
    reopened.getByRole("button", { name: /CODEX_BROWSER_TITLE/ }),
  ).toBeVisible();
  expect(starts).toBe(1);
  expect(await readReceipts(receipts)).toHaveLength(1);
});

test("a committed reply followed by a connection change cannot move to the old child", async ({
  page,
  soda,
}) => {
  test.setTimeout(60_000);
  let requestId = 0,
    starts = 0,
    delivered = false,
    child: { pane_id: string; run_id: string } | undefined;
  let disconnect: (() => void) | undefined;
  await page.routeWebSocket("**/api/v1/ws", (route) => {
    const server = route.connectToServer();
    disconnect = () =>
      route.close({ code: 1012, reason: "test navigation invalidation" });
    route.onMessage((raw) => {
      const value = JSON.parse(String(raw));
      if (value.method === "agent_resume") {
        starts++;
        requestId = value.id;
      }
      server.send(raw);
    });
    server.onMessage((raw) => {
      const value = JSON.parse(String(raw));
      if (requestId && value.id === requestId && value.result) {
        child = value.result;
        delivered = true;
      }
      route.send(raw);
    });
  });
  let arrived!: () => void,
    release!: () => void,
    heldOnce = false;
  const entered = new Promise<void>((resolve) => {
    arrived = resolve;
  });
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route("**/api/v1/panes/*/status", async (route) => {
    if (!delivered || heldOnce) {
      await route.continue();
      return;
    }
    heldOnce = true;
    const response = await route.fetch();
    arrived();
    await held;
    try {
      await route.fulfill({ response });
    } catch {
      /* Connection change may cancel this read. */
    }
  });
  const wire = frames(page);
  try {
    const { receipts } = await setupCodex(page, soda);
    const source = await activePane(page).getAttribute("data-pane-id");
    const dialog = await openCodex(page);
    await dialog.getByRole("button", { name: "別ペインで再開" }).click();
    await entered;
    expect(child).toBeDefined();
    expect(starts).toBe(1);
    const receivedBefore = wire.received.length;
    disconnect!();
    await expect(page.locator(".connection")).toHaveText("接続済み");
    release();
    await expect(activePane(page)).toHaveAttribute("data-pane-id", source!);
    await expect
      .poll(() =>
        wire.received
          .slice(receivedBefore)
          .some(
            (frame) =>
              frame.event === "terminal_commit" && frame.pane_id === source,
          ),
      )
      .toBe(true);
    await expect(dialog).toHaveCount(0);
    await expect
      .poll(async () => (await readReceipts(receipts)).length)
      .toBe(1);
    const receipt = (await readReceipts(receipts))[0]!;
    expect(receipt.pane).toBe(child!.pane_id);
    expect(receipt.run).toBe(child!.run_id);
    expect(starts).toBe(1);
    await input(page).focus();
    await input(page).pressSequentially("ORIGIN_AFTER_INVALIDATION");
    await input(page).press("Enter");
    await expect(
      activePane(page).locator(".xterm-accessibility-tree"),
    ).toContainText("ORIGIN_AFTER_INVALIDATION");
    await expect(activePane(page)).toHaveAttribute("data-pane-id", source!);
  } finally {
    release();
  }
});

test("project changes away and back invalidate a pending child navigation", async ({
  page,
  soda,
}) => {
  test.setTimeout(60_000);
  let requestId = 0,
    starts = 0,
    delivered = false,
    heldOnce = false;
  await page.routeWebSocket("**/api/v1/ws", (route) => {
    const server = route.connectToServer();
    route.onMessage((raw) => {
      const value = JSON.parse(String(raw));
      if (value.method === "agent_resume") {
        starts++;
        requestId = value.id;
      }
      server.send(raw);
    });
    server.onMessage((raw) => {
      const value = JSON.parse(String(raw));
      if (requestId && value.id === requestId && value.result) delivered = true;
      route.send(raw);
    });
  });
  let entered!: () => void, release!: () => void;
  const arrived = new Promise<void>((resolve) => {
    entered = resolve;
  });
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route("**/api/v1/panes/*/status", async (route) => {
    if (!delivered || heldOnce) {
      await route.continue();
      return;
    }
    heldOnce = true;
    const response = await route.fetch();
    entered();
    await held;
    try {
      await route.fulfill({ response });
    } catch {
      /* Closing the view may cancel this read. */
    }
  });
  const wire = frames(page);
  try {
    const { project, receipts } = await setupCodex(page, soda);
    const other = join(soda.directory, "other-project");
    await mkdir(other);
    const workspace = (await state(page, soda)).snapshot.workspaces[0]!.id;
    const connection = String(
      wire.received.find((frame) => frame.event === "welcome")!.connection_id,
    );
    const source = await activePane(page).getAttribute("data-pane-id");
    await projectChange(page, soda, connection, workspace, project);
    await expect
      .poll(
        async () =>
          (await state(page, soda)).snapshot.workspaces[0]!.project_dir,
      )
      .toBe(project);
    const dialog = await openCodex(page);
    await dialog.getByRole("button", { name: "別ペインで再開" }).click();
    await arrived;
    const before = wire.received.length;
    await projectChange(page, soda, connection, workspace, other);
    await expect
      .poll(() =>
        wire.received
          .slice(before)
          .some(
            (frame) =>
              frame.event === "state_changed" &&
              JSON.stringify(frame).includes(other),
          ),
      )
      .toBe(true);
    await projectChange(page, soda, connection, workspace, project);
    await expect
      .poll(() =>
        wire.received
          .slice(before)
          .some(
            (frame) =>
              frame.event === "state_changed" &&
              JSON.stringify(frame).includes(project),
          ),
      )
      .toBe(true);
    release();
    await expect
      .poll(
        async () =>
          !(await dialog.isVisible()) ||
          (await dialog.getByRole("alert").isVisible()),
      )
      .toBe(true);
    await expect(activePane(page)).toHaveAttribute("data-pane-id", source!);
    await expect(dialog.getByRole("alert")).toContainText("変わりました");
    await expect
      .poll(async () => (await readReceipts(receipts)).length)
      .toBe(1);
    expect(starts).toBe(1);
    await dialog.getByRole("button", { name: "閉じる", exact: true }).click();
    await input(page).focus();
    await input(page).pressSequentially("ORIGIN_PROJECT_UNCHANGED");
    await input(page).press("Enter");
    await expect(
      activePane(page).locator(".xterm-accessibility-tree"),
    ).toContainText("ORIGIN_PROJECT_UNCHANGED");
  } finally {
    release();
  }
});

test("history clears stale rows across searches and reconnects and shows partial and error states", async ({
  page,
  soda,
}) => {
  test.setTimeout(60_000);
  let disconnect: (() => void) | undefined,
    firstList = true,
    holdReconnect = false;
  let releaseOld!: () => void,
    oldArrived!: () => void,
    releaseReconnect!: () => void,
    reconnectArrived!: () => void;
  const oldHeld = new Promise<void>((resolve) => {
    releaseOld = resolve;
  });
  const oldSeen = new Promise<void>((resolve) => {
    oldArrived = resolve;
  });
  const reconnectHeld = new Promise<void>((resolve) => {
    releaseReconnect = resolve;
  });
  const reconnectSeen = new Promise<void>((resolve) => {
    reconnectArrived = resolve;
  });
  let starts = 0;
  await page.routeWebSocket("**/api/v1/ws", (route) => {
    const server = route.connectToServer();
    disconnect = () =>
      route.close({ code: 1012, reason: "history generation test" });
    const queries = new Map<number, string>();
    route.onMessage((raw) => {
      const frame = JSON.parse(String(raw));
      if (frame.method === "agent_resume") starts++;
      if (frame.method === "agent_sessions")
        queries.set(frame.id, frame.params?.query ?? "");
      server.send(raw);
    });
    server.onMessage((raw) => {
      const frame = JSON.parse(String(raw));
      if (!queries.has(frame.id)) {
        route.send(raw);
        return;
      }
      const query = queries.get(frame.id);
      queries.delete(frame.id);
      if (firstList) {
        firstList = false;
        route.send(
          JSON.stringify({
            ...frame,
            result: { ...frame.result, partial: true },
          }),
        );
        return;
      }
      if (query === "HOLD_OLD") {
        oldArrived();
        void oldHeld.then(() => route.send(raw));
        return;
      }
      if (query === "FORCE_ERROR") {
        route.send(
          JSON.stringify({ id: frame.id, error: { code: "agent_internal" } }),
        );
        return;
      }
      if (holdReconnect) {
        holdReconnect = false;
        reconnectArrived();
        void reconnectHeld.then(() => route.send(raw));
        return;
      }
      route.send(raw);
    });
  });
  try {
    await setupCodex(page, soda);
    await page
      .getByRole("button", { name: "セッション履歴", exact: true })
      .click();
    let dialog = page.getByRole("dialog", {
      name: "セッション履歴",
      exact: true,
    });
    await expect(
      dialog.getByText("探索上限内のセッションを表示しています。"),
    ).toBeVisible();
    await dialog.getByRole("button", { name: /CODEX_BROWSER_TITLE/ }).click();
    await dialog.getByLabel("過去セッションを検索").fill("HOLD_OLD");
    await dialog.getByRole("button", { name: "検索・更新" }).click();
    await oldSeen;
    await expect(
      dialog.getByRole("button", { name: /CODEX_BROWSER_TITLE/ }),
    ).toHaveCount(0);
    await expect(
      dialog.getByRole("button", { name: "別ペインで再開" }),
    ).toHaveCount(0);
    await dialog.getByLabel("過去セッションを検索").fill("CODEX_BROWSER_TITLE");
    await dialog.getByRole("button", { name: "検索・更新" }).click();
    releaseOld();
    await expect(
      dialog.getByRole("button", { name: /CODEX_BROWSER_TITLE/ }),
    ).toBeVisible();
    await dialog.getByLabel("過去セッションを検索").fill("FORCE_ERROR");
    await dialog.getByRole("button", { name: "検索・更新" }).click();
    await expect(dialog.getByRole("alert")).toContainText(
      "取得できませんでした",
    );
    await expect(
      dialog.getByRole("button", { name: /CODEX_BROWSER_TITLE/ }),
    ).toHaveCount(0);
    await dialog.getByLabel("過去セッションを検索").fill("NO_MATCHING_SESSION");
    await dialog.getByRole("button", { name: "検索・更新" }).click();
    await expect(dialog.getByText("セッションはありません。")).toBeVisible();
    await dialog.getByLabel("過去セッションを検索").fill("CODEX_BROWSER_TITLE");
    await dialog.getByRole("button", { name: "検索・更新" }).click();
    await dialog.getByRole("button", { name: /CODEX_BROWSER_TITLE/ }).click();
    holdReconnect = true;
    disconnect!();
    await expect(dialog).toHaveCount(0);
    await expect(page.locator(".connection")).toHaveText("接続済み");
    await page
      .getByRole("button", { name: "セッション履歴", exact: true })
      .click();
    dialog = page.getByRole("dialog", { name: "セッション履歴", exact: true });
    await reconnectSeen;
    await expect(
      dialog.getByRole("button", { name: /CODEX_BROWSER_TITLE/ }),
    ).toHaveCount(0);
    await expect(
      dialog.getByRole("button", { name: "別ペインで再開" }),
    ).toHaveCount(0);
    releaseReconnect();
    await expect(
      dialog.getByRole("button", { name: /CODEX_BROWSER_TITLE/ }),
    ).toBeVisible();
    expect(starts).toBe(0);
  } finally {
    releaseOld();
    releaseReconnect();
  }
});

test("closing history after resume is sent does not launch again", async ({
  page,
  soda,
}) => {
  test.setTimeout(60_000);
  let requestId = 0,
    starts = 0,
    accepted!: () => void,
    release!: () => void;
  const seen = new Promise<void>((resolve) => {
    accepted = resolve;
  });
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.routeWebSocket("**/api/v1/ws", (route) => {
    const server = route.connectToServer();
    route.onMessage((raw) => {
      const frame = JSON.parse(String(raw));
      if (frame.method === "agent_resume") {
        starts++;
        requestId = frame.id;
      }
      server.send(raw);
    });
    server.onMessage((raw) => {
      const frame = JSON.parse(String(raw));
      if (requestId && frame.id === requestId && frame.result) {
        accepted();
        void held.then(() => route.send(raw));
        return;
      }
      route.send(raw);
    });
  });
  try {
    const { receipts } = await setupCodex(page, soda);
    const source = await activePane(page).getAttribute("data-pane-id");
    const dialog = await openCodex(page);
    await dialog.getByRole("button", { name: "別ペインで再開" }).click();
    await seen;
    await expect
      .poll(async () => (await readReceipts(receipts)).length)
      .toBe(1);
    await dialog.getByRole("button", { name: "閉じる", exact: true }).click();
    release();
    await expect(activePane(page)).toHaveAttribute("data-pane-id", source!);
    await page
      .getByRole("button", { name: "セッション履歴", exact: true })
      .click();
    const reopened = page.getByRole("dialog", {
      name: "セッション履歴",
      exact: true,
    });
    await expect(
      reopened.getByRole("button", { name: /CODEX_BROWSER_TITLE/ }),
    ).toBeVisible();
    expect(starts).toBe(1);
    expect(await readReceipts(receipts)).toHaveLength(1);
  } finally {
    release();
  }
});
