# 検証 · 開いているグラフで現在の停止を反映する

固定製品コミット `f8a9a14c4bf62d99bb5ce3df901978009a10af18`。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の同じ改訂で配送後の確定設定を採用する動作を参照した。

- AC1。現在のローカルグラフの上限通知から、通常管理WSの設定を取得した。同じ改訂で、方向と端点を保持して線の停止を描画した。グラフを閉じている間は通知を表示し、通常の設定要求数を維持した。開き直す際の設定取得は一回だった。旧の読み取りを保留したまま同じ接続で再表示した場合と、物理通常接続を切り替えた場合について、旧応答が現在の線と管理欄を更新しないことを確認した。
- AC2。初回、履歴購読の欠落復旧、保存の途中では先行の処理を完了してから自動取得を一回行った。進行中の複数通知も一回にまとまった。自動取得が先の保存と、送信前取消の両方で旧読取りを破棄し、現在の処理が終わってから一回取得した。取得の失敗は最後の停止表示を残して警告を出し、既存の更新が警告を閉じた。物理の管理要求数と結果を実ブラウザで確認した。
- AC3。Linux実PTYの上限1の配送で、ブラケット付きペーストの本文とEnterを確認した。上限前後で同じ設定改訂、同じ線の停止属性と管理欄の再開、入力値・編集基準・フォーカスを確認した。通知からの処理は既存の設定を読み、一切の保存や端末の送信を発生させなかった。利用者が下書きを破棄して明示再開すると、現在の改訂による一回の保存で線が再開した。

## 負の対照

外部の固定コミットで管理欄の操作開始が自動取得を失効させる処理だけを外し、配布Vueと組込みRustサーバーを再生成した。自動取得が先の保存で、同じ改訂の古い応答がDOMを実行可能の表示に戻したことを試験が検知した（Playwright終了1）。次はPlaywrightの生の抜粋。

```text
    Error: expect(locator).toHaveAttribute(expected) failed

    Locator: getByRole('dialog', { name: '連携グラフ', exact: true }).locator('[data-graph-edge]')
    Expected: "true"
    Timeout: 8000ms
    Error: element(s) not found

    Call log:
      - Expect "toHaveAttribute" getByRole('dialog', { name: '連携グラフ', exact: true }).locator('[data-graph-edge]') with timeout 8000ms
      - waiting for getByRole('dialog', { name: '連携グラフ', exact: true }).locator('[data-graph-edge]')
        14 × locator resolved to <g data-v-5350c496="" data-graph-kind="trigger" data-graph-paused="false" class="line-trigger thick" data-graph-to="7656a146-27d3-465f-bacd-ff7f52c743de" data-graph-edge="fd4bd8bd-ee04-4721-b006-0987e550584b" data-graph-from="68e2e37a-6d61-47a4-b072-d0433d0a4c8b">…</g>
           - unexpected value "false"


      1219 |   const ordinary = await ordinaryPromise;
      1220 |   expect(ordinary.message.result?.revision).toBe(passive.message.result?.revision);
    > 1221 |   await expect(edges(page)).toHaveAttribute('data-graph-paused', 'true');
           |                             ^
      1222 |   const nextWritePromise = delay.hold('graph_links_update');
      1223 |   ordinary.release(withGraphPause(ordinary, true));
      1224 |   const nextWrite = await nextWritePromise;
        at /tmp/soda-graph-refresh-acceptance.hFrKS3VR/tree/web/tests/graph-links.spec.ts:1221:29
```

候補へ復元後、LocalGraphのソースと配布JS・CSSを固定コミットとバイト比較した。編集中の画面を実ブラウザで再試験した。

## 固定コミットの外部起動確認

最初のローカル実行ではCargoが前の組込みアセットを持った実行ファイルを再利用し、試験の起動時に配布JS一致の検査が検知した。組込みを再コンパイルして開始時の一致を確認し、対象Chromiumの4件が通った。外部作業ツリーでは型検査、アセット再生成と一致、Rustサーバーの再ビルドを行う固定候補の `aidev smoke` を実行した。

`aidev smoke` は終了0。Vitestは43ファイル637件、実Chromiumは19件（線と履歴16件、開閉と移動3件）で計656件通過した。外部作業ツリーの製品ファイルは固定コミットと一致した。
