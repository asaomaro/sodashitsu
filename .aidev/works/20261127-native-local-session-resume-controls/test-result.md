# テスト結果 · Linuxの過去セッションを開いて別ペインで再開する

## T1 · 履歴と再開の共有契約

- 管理クライアントのRustテスト17件が通過した。実WebSocketで、次の送信前に到着済みの構成更新を取り込み、基準が変わった場合の再開要求は0回だった。送信後から応答の前、応答後の物理接続でも構成を追えることを確認した。
- サーバーの実WebSocketで検索語の200 UTF-16単位を許可し、201単位を拒否した。Web clientと履歴のテスト151件で、型と上限、送信前の取消、開始後の結果不明と再送抑止を確認した。
- Vue型検査、端末版のRustコンパイル、指定の書式検査が通過した。配布の通常画面と実PTYをつなぐ結合検証は後続で行う。

## T2 · 配布Vueで履歴を検索して再開

- 固定配布候補と合成Claude Code記録の実Chromium試験が通過した。検索を変えると旧行と再開の選択を破棄した。一回の再開要求で、履歴に記録した場所と異なる現在の基準ディレクトリを使い、固定の `--resume ID` で起動した。サーバーのworkspace、tab、pane、runの4 IDと子の実行情報を照合し、子の入力欄へのフォーカスと通常入力を確認した。
- 最初の候補では、子の4 IDをそのまま三項目の厳密な状態照会に渡して失敗した。状態照会には三項目を渡し、tabは構成で照合する。次の候補は子を選んでもダイアログ閉鎖時の既定のフォーカス復帰で入力欄へ移らなかった。閉鎖後の基準を取り直し、照合中に利用者がフォーカスを変えた場合は尊重するように修正した。
- Vue型検査、Web配布とRust releaseビルドが通過した。Chromiumは対象ファイルを選んだ一時設定で実行した。通常設定への登録と二つ目のエンジンや遅延結果の検証はT4で扱う。

### 修正前の実Chromiumの失敗

```text
Error: expect(locator).toHaveCount(expected) failed

    Locator:  getByRole('dialog', { name: 'セッション履歴', exact: true })
    Expected: 0
    Received: 1
    Timeout:  8000ms

    Call log:
      - Expect "toHaveCount" getByRole('dialog', { name: 'セッション履歴', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: 'セッション履歴', exact: true })
        20 × locator resolved to 1 element
           - unexpected value "1"


      80 |   await dialog.getByRole("button", { name: /HISTORY_BROWSER_TITLE/ }).click();
      81 |   await dialog.getByRole("button", { name: "別ペインで再開" }).click();
    > 82 |   await expect(dialog).toHaveCount(0);
         |                        ^
      83 |   const starts = wire.sent.filter((frame) => frame.method === "agent_resume");
      84 |   expect(starts).toHaveLength(1);
      85 |   expect(starts[0]!.params).toMatchObject({
        at /workspaces/sodashiitsu-rust/web/tests/agent-history.spec.ts:82:24
```

```text
Error: expect(locator).toBeFocused() failed

    Locator:  locator('.pane-surface[data-active=true]').getByLabel('端末への入力', { exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" locator('.pane-surface[data-active=true]').getByLabel('端末への入力', { exact: true }) with timeout 8000ms
      - waiting for locator('.pane-surface[data-active=true]').getByLabel('端末への入力', { exact: true })
        20 × locator resolved to <textarea tabindex="0" autocorrect="off" spellcheck="false" aria-label="端末への入力" autocapitalize="off" aria-multiline="false" class="xterm-helper-textarea"></textarea>
           - unexpected value "inactive"


      100 |     response.pane_id,
      101 |   );
    > 102 |   await expect(input(page)).toBeFocused();
          |                             ^
      103 |   await expect
      104 |     .poll(async () => {
      105 |       try {
        at /workspaces/sodashiitsu-rust/web/tests/agent-history.spec.ts:102:29
```

## T3 · Linux実TTY

固定releaseの `soda` と `sodactl` のビルド、対象書式、TUIライブラリ114件が通過した。実TTYでClaudeは現在のPJ、CodexはPJ未設定時の元の起動場所を選んだ。別タブの実子でIDと引数を確認し、フォーカス移動後の通常入力と元タブへの復帰後の通常入力をそれぞれ確認した。実行ログは `/tmp/soda-resume-t3-main-{fmt,tests,build,tty}.log`。

初回の隔離試験で実際の別タブ作成に対し同一タブを前提に照合していたことと、子の状態反映前に初回入力を受け得ることを確認した。応答の新タブと物理接続を照合し、必要な状態とフォーカスの反映後に入力を有効化した。元タブへ戻る試験も端末の描画と管理APIのフォーカスの双方を待つよう修正した。

## T4 · 固定配布用の検証と利用手順

- ChromiumでClaudeとCodexを実サーバー・実PTYから再開した。要求の基準と応答の子のID、プロジェクトを優先する引数、子への通常入力を確認した。実TTYではClaudeのPJ優先、Codexの元の起動場所への再開、子と元それぞれへの通常入力を確認した。履歴画面の操作キーは元に送られない。
- 確定応答を遮断して再接続し、結果不明の表示と、物理WSの開始要求1回・実起動1回を照合した。別の試験で成功応答受領後に状態照会を保留し、接続を替えた場合と同じ接続でPJをX→Y→Xと変えた場合に、元ペインを維持することを確認した。開始後に履歴を閉じて応答を解放しても、元ペインと1回の要求・起動を維持した。
- 同一接続で旧検索の応答を保留し、再検索直後の行と選択の解除、解放後の最新結果、実サーバーの空一覧を確認した。実応答に探索上限または取得エラーを注入したケースではその区別と行の解除を確認した。再接続直後も旧行と選択がなく、開始要求は0。破棄した物理WSから旧フレームを強制再配送する試験は行っていない。
- 端末版とChromiumを `scripts/smoke --agent-session-ui` とaidevに登録し、WebとTUIの操作手順、結果不明時の表示確認を記載した。

### 負の対照

実TTYでは履歴操作が入る前の固定バイナリで履歴画面の観測が失敗した。Chromiumでは隔離したブラウザーで配信JS中のPJ世代条件だけを2か所外し、同じ実PJ変更と応答保留で別ペインへ移動する回帰を再現した。配信JSは試験中のルーティングで差し替えた。製品ファイルは復元後に一致を確認した。

```text
Traceback (most recent call last):
  File "/tmp/soda-resume-t4-tty.py", line 126, in <module>
    scenario('claude', True)
  File "/tmp/soda-resume-t4-tty.py", line 85, in scenario
    at = send(tty, b'\x02H', b'Session history')
         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/tmp/soda-resume-t4-tty.py", line 45, in send
    return tty.until(marker, before, timeout=15)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Session history'
```

```text
Running 1 test using 1 worker

(node:1255975) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] web/tests/agent-history.spec.ts:417:1 › project changes away and back invalidate a pending child navigation
  1) web/tests/agent-history.spec.ts:417:1 › project changes away and back invalidate a pending child navigation

    Error: expect(locator).toHaveAttribute(expected) failed

    Locator:  locator('.pane-surface[data-active=true]')
    Expected: "472353b5-6862-479b-88e3-05267834f5bb"
    Received: "e06dc05a-d0f8-4ef7-85da-f685c4faa964"
    Timeout:  8000ms

    Call log:
      - Expect "toHaveAttribute" locator('.pane-surface[data-active=true]') with timeout 8000ms
      - waiting for locator('.pane-surface[data-active=true]')
        19 × locator resolved to <section data-v-3d53e628="" data-active="true" class="pane-surface" aria-label="端末 e06dc05a" id="layout-e06dc05a-d0f8-4ef7-85da-f685c4faa964" data-pane-id="e06dc05a-d0f8-4ef7-85da-f685c4faa964">…</section>
           - unexpected value "e06dc05a-d0f8-4ef7-85da-f685c4faa964"


      516 |     release();
      517 |     await expect.poll(async () => !await dialog.isVisible() || await dialog.getByRole("alert").isVisible()).toBe(true);
    > 518 |     await expect(activePane(page)).toHaveAttribute("data-pane-id", source!);
          |                                    ^
      519 |     await expect(dialog.getByRole("alert")).toContainText("変わりました");
      520 |     await expect
      521 |       .poll(async () => (await readReceipts(receipts)).length)
        at /tmp/soda-resume-t4-BPsnY2/tree/web/tests/agent-history.spec.ts:518:36

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    web/test-results/agent-history-project-chan-3c83f--a-pending-child-navigation/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: web/test-results/agent-history-project-chan-3c83f--a-pending-child-navigation/error-context.md


  1 failed
    web/tests/agent-history.spec.ts:417:1 › project changes away and back invalidate a pending child navigation
```

### 横断点検の回帰

既存の `AddTab` が子へフォーカスを設定すること、同じ子を表示した後で利用者が元を選ぶと開始前と同じフォーカス値でも遷移が失効することを、現行ドメインとTUIの世代判定で確認した。旧条件だけに戻した隔離対照では、同じ回帰試験が失敗した。個々の保存パケットの後着を実TTYで強制した結果は含まない。

```text
failures:

---- view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten stdout ----

thread 'view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten' (1274997) panicked at crates/tui/src/view/tab/history.rs:237:9:
assertion failed: !guard.valid_for(Some(child))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 114 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

### 実TTYで見つかった取消復帰の差

履歴を開く直前の実TTY入力は届いていたが、Esc後に元のペイン表示と可視カーソルを観測して直ちに入力すると、同じrunが稼働中でも最初の入力が消えた。試験の標準出力には取消後の元シェル画面が再描画され、先に送り済みのマーカーだけが残っていた。初回投影ACKと入力受付の確認より前にカーソルを表示していたため、履歴から戻る場合のカーソル表示を通常入力の有効化後へ移した。他のオーバーレイの復帰経路は共通のまま使う。

```text
AssertionError: outer PTY did not display b'T4_ORIGIN_READY'
```

### 横断修正後の対象試験

- TUIライブラリ117件、履歴と左右キー隔離の対象9件が通過した。32列で操作案内、長い作業場所の全ページ、同じ末尾と異なる先頭、更新のUTC時刻を確認した。
- 取消後の第一キーを待ち時間なしで送る実TTYをClaudeとCodexで確認した。両方で同じサーバーの子への通常入力、元への戻りと入力、起動がそれぞれ1回であることを確認した。子が作成された時点のサーバーのフォーカスも照合した。
- 先行受入済みのreleaseサーバーテストは履歴3件・再開6件が通過した。実WSで履歴の観測枠と資格失効、再開前に記録・PJが変わる場合、close送信中の確定禁止、確定応答喪失と起動枠、実PTYの両エンジンの引数を確認した。Webでの実際の再送回数は別途Chromiumで観測した。

## 固定候補 `bac6f117` の受け入れ

作業フォルダ外の独立worktreeと固定releaseの `soda` ・ `sodactl` でaidev smoke 2本が通過した。Chromiumは実サーバーに接続した7件。実TTYは合成履歴とCLIの隔離fixtureを用いたClaude・Codexの両ケースを通過した。固定結果の生出力を付す。部分一覧・取得エラーはプロトコルの応答を注入して表示を確認した。破棄済み物理WSの旧フレーム再配送と実TTYの個別状態通知の後着は、実機スモークの対象に含まない。

```text
Detached SHA: bac6f11735ddf50385bab7b0fb18f608c737e204 path: /tmp/soda-session-resume-fixed-zj18l_ac/tree
smoke: 20261127-native-local-session-resume-controls
$ env PYTHONDONTWRITEBYTECODE=1 python3 /tmp/soda-session-resume-fixed-zj18l_ac/tree/scripts/smoke_terminal_session_history.py /workspaces/sodashiitsu-rust/target/release/soda /workspaces/sodashiitsu-rust/target/release/sodactl
ok claude project {'cwd': '/tmp/soda-resume-tty-4ig35e41/project-T4', 'args': ['--resume', 'native-history-same-id'], 'pane': '5232f596-9cb5-41ec-9de8-b92ffd7aa974', 'run': 'f972132e-b61a-431a-ab16-50fde5fa4b76'}
ok codex base {'cwd': '/tmp/soda-resume-tty-fzxk7uel/base-T4', 'args': ['resume', '11111111-1111-4111-8111-111111111111', '--cd', '/tmp/soda-resume-tty-fzxk7uel/base-T4'], 'pane': 'ad7ee687-d496-473d-910e-593b17490c52', 'run': 'ae248913-7be7-445b-a32d-f505fd1c091f'}
$ cd /tmp/soda-session-resume-fixed-zj18l_ac/tree/web && env SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/target/release/soda SODA_TEST_SODACTL_BIN=/workspaces/sodashiitsu-rust/target/release/sodactl node /workspaces/sodashiitsu-rust/web/node_modules/@playwright/test/cli.js test --config playwright.config.ts agent-history.spec.ts

Running 7 tests using 1 worker

(node:1315623) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/7] tests/agent-history.spec.ts:16:1 › past sessions search and resume into the verified child
[2/7] tests/agent-history.spec.ts:211:1 › Codex resumes in the configured project and accepts input
[3/7] tests/agent-history.spec.ts:267:1 › lost resume reply reports unknown and does not start again on reconnect
[4/7] tests/agent-history.spec.ts:318:1 › a committed reply followed by a connection change cannot move to the old child
[5/7] tests/agent-history.spec.ts:417:1 › project changes away and back invalidate a pending child navigation
[6/7] tests/agent-history.spec.ts:535:1 › history clears stale rows across searches and reconnects and shows partial and error states
[7/7] tests/agent-history.spec.ts:678:1 › closing history after resume is sent does not launch again
  7 passed (25.0s)
smoke: pass (exit 0, 2 本)
Config restored byte-for-byte and clean
```
