# 検証 · 配送結果と現在の履歴をVueへ表示

固定製品コミット `7a01ca1295802360ddeff244da97b19521f67bf4` の外部作業ツリーから、配布Vueを再生成して変更がないことを照合し、組込みアセットのRustサーバーをビルドした。通常のログイン、実Chromium、隔離Linux PTYで検証した。表示の参照は固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の連携結果表示。

- AC1。実ブラウザーで登録応答を保留した間に閉じ直した。旧IDを解除した後に新規登録し、旧IDの結果が表示されないことを、実際に線へ出た結果の履歴からも確認した。Vitestで接続・画面・ID、欠落、u64の先頭ゼロと上限、期限超過による接続交代、別機器の拒否、通常操作の送信を確認した。
- AC2。二つのChromiumで、同じ実PTY配送に対応する線の「送信済み」と消灯を確認した。片方は動きを減らす設定で、強調の線にアニメーションがないことをDOMの計算済みスタイルから確認した。新しい結果が1.5秒以内に来た場合は以前の期限で消えず、新しい結果が表示された。現在の線を削除すると表示が消え、旧IDと削除済みの線から表示を復元しなかった。
- AC3。開いている線に二つの結果が来たとき、保留中の一つの読取りに続いて追加を一度だけ実行し、画面の行が重複せず更新された。欠落後に新しい購読を登録して履歴を取り直し、旧応答を遅らせてその行が表示されないことを確認した。異なる線と接続、手動更新も既存の実ブラウザー試験で確認した。
- AC4。各ブラウザーの現在の線と履歴を観測し、受信側の実PTYが読んだブラケット付きペーストとEnterを固定本文のバイト列と照合した。隔離したCodexの前面と実際のPTYで稼働から待機への遷移を作った。現在の線の選択で実端末にフォーカスを戻し、通常キーを入力できた。既存のグラフ表示、設定保存と競合、キーボード、切断、モーダル、端末への移動も検証した。

## 独立起動確認

外部作業ツリーで `aidev smoke` が終了0。型検査、配布アセットの再現、Vitest 42ファイル632件、固定サーバーの実Chromium 14件が通過した。合計646件。合格した範囲の失敗とskipは0件。使用バイナリの組込みアセットをブラウザー試験のハーネスが照合した。

## 負の対照

旧購読IDの照合を外すと、閉じた画面の購読から現在の利用側へ結果が追加され、Client試験が失敗した。欠落で旧履歴の世代を進めない場合は、旧応答を待つ状態が残り、新しい購読の履歴を要求できず、実Chromiumの観測試験が失敗した（各終了1）。後者は配布アセットとRustサーバーを実際に再ビルドした。検証用の変更を戻し、元のファイルと一致することを確認した。固定版を再ビルドし、旧履歴応答の実Chromium試験が再び通過した。

```text
RUN  v5.0.1 /tmp/soda-web-graph-runs-acceptance.i0jXvfXo/tree/web

 ❯ tests/client.test.ts (127 tests | 1 failed | 126 skipped) 36ms
   × unwatches the retired graph ID before opening a replacement and keeps ordinary requests moving 34ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/client.test.ts > unwatches the retired graph ID before opening a replacement and keeps ordinary requests moving
AssertionError: expected [ { kind: 'fired', …(2) }, …(3) ] to deeply equal [ { kind: 'ready' }, …(1) ]

- Expected
+ Received

@@ -1,8 +1,26 @@
  [
    {
+     "kind": "fired",
+     "link": "11111111-1111-4111-8111-111111111111",
+     "run": {
+       "atMs": 12,
+       "preview": "現在の結果",
+       "result": "sent",
+     },
+   },
+   {
      "kind": "ready",
+   },
+   {
+     "kind": "fired",
+     "link": "11111111-1111-4111-8111-111111111111",
+     "run": {
+       "atMs": 12,
+       "preview": "現在の結果",
+       "result": "sent",
+     },
    },
    {
      "kind": "fired",
      "link": "11111111-1111-4111-8111-111111111111",
      "run": {

 ❯ tests/client.test.ts:216:19
    214|   await tick();
    215|   expect(old).toEqual([]);
    216|   expect(current).toEqual([
       |                   ^
    217|     { kind: 'ready' }, { kind: 'fired', link: P, run: { atMs: 12, resu…
    218|   ]);

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed (1)
      Tests  1 failed | 126 skipped (127)
   Start at  03:22:54
   Duration  698ms (transform 79%, import 14%, tests 6%)
```

```text
Running 1 test using 1 worker

(node:3658525) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/graph-links.spec.ts:961:1 › refreshes an open history after concurrent results and fences an old reply at a gap
  1) tests/graph-links.spec.ts:961:1 › refreshes an open history after concurrent results and fences an old reply at a gap

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: 4
    Received: 3

    Call Log:
    - Timeout 8000ms exceeded while waiting on the predicate

      1000 |   const restoredHistory = delay.hold('graph_history');
      1001 |   recovery.release();
    > 1002 |   await expect.poll(() => reads().length).toBe(4);
           |                                           ^
      1003 |   const restored = await restoredHistory;
      1004 |   held.release({ runs: [{ ...latest, text: '旧購読から届いた行' }] });
      1005 |   await expect(history.getByText('旧購読から届いた行')).toHaveCount(0);
        at /tmp/soda-web-graph-runs-acceptance.i0jXvfXo/tree/web/tests/graph-links.spec.ts:1002:43

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/graph-links-refreshes-an-o-e0fa0-ences-an-old-reply-at-a-gap/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/graph-links-refreshes-an-o-e0fa0-ences-an-old-reply-at-a-gap/error-context.md


  1 failed
    tests/graph-links.spec.ts:961:1 › refreshes an open history after concurrent results and fences an old reply at a gap
```

## 実装中の試験手順の修正

実Chromiumの最初の試験は、すでにワークスペースがある画面で初期画面の作成ボタンを探した。二つ目は認証済みの通常REST経路で作成するように直し、同じPTY検証が通過した。テスト中のDOMの型変換も型検査に合わせて修正した。実装途中の出力もアーカイブに含めた。

[生ログ、起動手順、負の対照の差分](evidence/vue-graph-results-validation.tar.gz)

## 検証範囲

Linuxの現在ローカルグラフと通常管理接続。実端末の配送組み合わせには隔離Codexフィクスチャを使った。別機器の結果、全画面への回数上限通知、他OSの個別確認は後続。
