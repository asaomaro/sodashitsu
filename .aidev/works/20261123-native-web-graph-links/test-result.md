# 検証 · Vueのローカル連携の線

固定チェックアウト `28c0f049`、製品差分 `a1d16ef4`。隔離サーバーが応答する組み込みJavaScriptとコミット済み `web/dist/assets/app.js` の全バイトを各ブラウザー試験の開始時に照合した。小さな確認用ワークスペースで実PTYを起動した。配布CSSも別にSHA-256を記録した。

## 判定

- AC1。停止中と稼働中で同名の端末を短縮UUIDと所属で区別し、選択結果の完全なUUIDを送信した。同じグラフに表示される実Node拡張のアプリは候補に入らなかった。設定を読んだ後に閉じたペインは、続く実 `graph_read` が更新した候補と線の両方から消えた。実OpenSSHの接続先へ切り替えると、入口と線の要求はなかった。
- AC2。3種の作成、トリガの条件と待機方針、承認の委任、値の上下限、個別と全体の停止・再開を通常の操作と実送信で確認した。種類切替と出力の一時無効で入力済みの行数を保持した。範囲外・取り消した下書き・確認を閉じた削除は更新を送らなかった。
- AC3。別認証の二つのブラウザーセッションで、異なる項目は両方を保存し、同じ項目の競合は自分の下書きと最新値を表示した。最新値の採用後に同値を保存しても更新はなかった。同じ線の重複と、別画面で停止された線の古い削除確認は送信を止めた。ブラウザーが出した更新の転送を保留し、他方が先に保存したとき、実Rustの `revision_conflict` を受け取った。読み直しても再送せず、利用者の再保存で停止状態と新しい設定が両方残った。
- AC4。実読取りの返事を止めた間に Escape で破棄確認を開き、取り消すと下書きに戻った。明示して破棄した後は更新が0件。実更新の確定済み応答を止め、同じ物理WSでの再表示と1013で交換したWSの両方で最新設定だけを読み直し、更新は各1件だった。確認の初期フォーカス、Tab、Escape、元のボタンへの復帰、キーと貼り付け中の `pane_input` 0件、閉じた後の通常コマンドの実PTY出力を観測した。

`pnpm --dir web typecheck` 成功。通常のVitestは 41ファイル、618件成功。試験作成中、選択欄のアクセシブル名には Playwright の `getByRole('combobox')` を使い、転送を保留した更新フレームは中継の解放後に実応答と照合するよう修正した。製品は同じ固定バイナリを使った。

## 修正前の負の対照

独立チェックアウトで、閉じる判定と、最新の端末による線の除外の2箇所をそれぞれ修正前に戻した。そのVueをViteでビルドし、試験用のブラウザーだけに配信して、固定Rustに接続した。両ケースで狙った画面観測が失敗した。試験後に元ファイルとテストを復元し `cmp` と `git diff --quiet` で照合した。

```text
$ ./run-negative.sh
Running 2 tests using 1 worker

(node:2857825) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/graph-links.spec.ts:356:1 › withdraws untransmitted preflight and preserves pending draft until the user decides
  1) tests/graph-links.spec.ts:356:1 › withdraws untransmitted preflight and preserves pending draft until the user decides

    Error: expect(locator).toBeFocused() failed

    Locator: getByRole('dialog', { name: '変更を破棄しますか？' }).getByRole('button', { name: '戻る', exact: true })
    Expected: focused
    Timeout: 8000ms
    Error: element(s) not found

    Call log:
      - Expect "toBeFocused" getByRole('dialog', { name: '変更を破棄しますか？' }).getByRole('button', { name: '戻る', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: '変更を破棄しますか？' }).getByRole('button', { name: '戻る', exact: true })


      371 |   await page.keyboard.press('Escape');
      372 |   const confirm = page.getByRole('dialog', { name: '変更を破棄しますか？' });
    > 373 |   await expect(confirm.getByRole('button', { name: '戻る', exact: true })).toBeFocused();
          |                                                                          ^
      374 |   await page.keyboard.press('Escape');
      375 |   await expect(prompt(page)).toHaveValue('未送信の下書き {output}');
      376 |   await page.keyboard.press('Escape');
        at /tmp/soda-graph-web-acceptance.yJc5qYHb/negative-tree/web/tests/graph-links.spec.ts:373:74

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    ../../negative-browser/graph-links-withdraws-untr-11e63-raft-until-the-user-decides/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: ../../negative-browser/graph-links-withdraws-untr-11e63-raft-until-the-user-decides/error-context.md


(node:2858516) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[2/2] tests/graph-links.spec.ts:434:1 › an endpoint closed between the settings read and topology refresh disappears from both rows and choices
  2) tests/graph-links.spec.ts:434:1 › an endpoint closed between the settings read and topology refresh disappears from both rows and choices

    Error: expect(locator).toBeVisible() failed

    Locator: getByRole('dialog', { name: '連携グラフ', exact: true }).getByRole('region', { name: '線の管理', exact: true }).getByText('線がありません。')
    Expected: visible
    Timeout: 8000ms
    Error: element(s) not found

    Call log:
      - Expect "toBeVisible" getByRole('dialog', { name: '連携グラフ', exact: true }).getByRole('region', { name: '線の管理', exact: true }).getByText('線がありません。') with timeout 8000ms
      - waiting for getByRole('dialog', { name: '連携グラフ', exact: true }).getByRole('region', { name: '線の管理', exact: true }).getByText('線がありません。')


      455 |   old.release();
      456 |   await expect(panel(page).getByRole('combobox', { name: '先の端末', exact: true }).locator(`option[value="${second}"]`)).toHaveCount(0);
    > 457 |   await expect(panel(page).getByText('線がありません。')).toBeVisible();
          |                                                   ^
      458 |   await expect(rows(page)).toHaveCount(0);
      459 |   await save(page);
      460 |   await expect(panel(page).getByRole('alert')).toContainText('端末が閉じられました');
        at /tmp/soda-graph-web-acceptance.yJc5qYHb/negative-tree/web/tests/graph-links.spec.ts:457:51

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    ../../negative-browser/graph-links-an-endpoint-cl-72952--from-both-rows-and-choices/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: ../../negative-browser/graph-links-an-endpoint-cl-72952--from-both-rows-and-choices/error-context.md


  2 failed
    tests/graph-links.spec.ts:356:1 › withdraws untransmitted preflight and preserves pending draft until the user decides
    tests/graph-links.spec.ts:434:1 › an endpoint closed between the settings read and topology refresh disappears from both rows and choices
Negative control exit: 1
Original sources and exact fixture restored.
```

## 独立起動確認

既存のブラウザー入口の確認なので、この作業ではCLIの新規コマンドやオプションは追加していない。独立Gitチェックアウトのaidevに実Chromium 9件を設定し、実PTY2つへの操作、既存グラフの3ケース、実OpenSSHによる接続先変更を実行した。設定は実行後に元のバイトへ戻した。

```text
$ ./scripts/aidev smoke 20261123-native-web-graph-links
smoke: 20261123-native-web-graph-links
$ /tmp/soda-graph-web-acceptance.yJc5qYHb/run-exact.sh

Running 9 tests using 1 worker

(node:2858363) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/9] tests/graph-links.spec.ts:70:1 › served settings distinguish real stopped, running and app panes and preserve terminal keyboard ownership
[2/9] tests/graph-links.spec.ts:197:1 › independent browser edits merge and overlapping edits and stale deletion remain explicit
[3/9] tests/graph-links.spec.ts:356:1 › withdraws untransmitted preflight and preserves pending draft until the user decides
[4/9] tests/graph-links.spec.ts:389:1 › reads committed state on the same and a new physical socket without replaying delayed changes
[5/9] tests/graph-links.spec.ts:430:1 › an endpoint closed between the settings read and topology refresh disappears from both rows and choices
[6/9] tests/graph-local.spec.ts:16:1 › local graph opens by keyboard and selects exact same-name stopped and running panes
[7/9] tests/graph-local.spec.ts:62:1 › retired preflight and old graph replies cannot move a pane or block manual retry
[8/9] tests/graph-local.spec.ts:140:1 › a selected graph pane uses the normal unzoom action and logout closes the graph
(node:2860189) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[9/9] tests/notifications.spec.ts:225:1 › served Vue switches notification authority across the real OpenSSH scope
  9 passed (1.1m)
smoke: pass (exit 0)
```

独立試験の生ログ・固定バイナリ/配布アセットのハッシュ・負の対照差分も保存した。 [検証記録](evidence/web-graph-socket-validation.tar.gz)

## 未検証の穴

このleafの環境都合のskipは0件。検証したブラウザーはChromium。線の設定を起点にした実行、キャンバスでの線の配置、他のクライアントとOSでの確認は親に残す。
