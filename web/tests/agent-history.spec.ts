import { expect } from "@playwright/test";
import { chmod, mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import {
  activePane,
  create,
  frames,
  input,
  login,
  state,
  test,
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
