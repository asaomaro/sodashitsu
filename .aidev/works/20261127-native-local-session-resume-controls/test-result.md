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
