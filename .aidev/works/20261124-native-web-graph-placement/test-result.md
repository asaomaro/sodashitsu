# テスト結果 · Webの連携グラフの自由配置

固定製品コミット `2c31416cba382b95087712971fa18ac827507001` から、外部作業ツリーでVueを再ビルドし、同じ資産を組み込んだRust配布版を起動した。

## 受け入れ基準

- AC1。固定配置からカード200×80と対応する囲いを実際に描いた。線の実端点、別のカードへのつながりと配送結果、ポインター中心のズーム、背景のパンと狭い画面での一覧を確認した。広い画面でも未配置を一覧で選び、配置済みのカードと未配置の間の線を維持した。
- AC2。実ポインターでカードと枠を動かした。線の始点、仮表示と保存前Esc、複数カードの相対位置、Alt、Shiftと方向キー、サーバーが補正した確定位置を観測した。保存要求は操作単位で一つだけ送った。
- AC3。二つの通常管理接続の進んだ改訂から、移動元が同じ競合の再送1回、相手も移動した競合の再送0回、再送も競合したときの打ち切りを観測した。線の停止と配置の双方を読み直し、保存結果不明は確定位置の取得だけで回復した。資格エラーでグラフを閉じ、保存中に狭い画面へ移った場合も同じカードにフォーカスを保った。
- AC4。単体156件、Chromium29件、計185件が固定版で合格した。Chromiumは実際のDOM矩形、描画された線、物理WebSocketの要求と応答、フォーカスで合否を判定した。

## 修正前の観測

初回のブラウザー確認は、表示の再取得完了を待つ前にキーを押す場面と、代理WebSocketが転送前のパケットを追えない場面で試験側の同期が不足していた。現在のカードの有効表示と代理の送信記録を待つ形にした。

```text
    Expected: 0
    Received: 1
    Expected: 2
    Received: 0
  2 failed
```

横断点検で見つかった4件は、修正前の製品を外部で再ビルドして同じ試験の失敗を観測した。

```text
    Expected: "true"
    Received: "false"
    Expected: 1
    Received: 0
    Expected: focused
    Received: inactive
    Expected: 0
    Received: 1
  4 failed
    tests/graph-links.spec.ts:1627:1 › placement rereads two real connection conflicts and never replays an unknown result
    tests/graph-links.spec.ts:1742:1 › draws a frontier edge between the canvas card and an unplaced card in the list
    tests/graph-local.spec.ts:340:1 › a move keeps card focus when the viewport switches to the list before the saved reply
    tests/graph-local.spec.ts:387:1 › explicit management denial from a selection or line read retires the current graph
```

横断修正後の初回確認では、CSS座標の小数差が0.001 CSS px未満残る場面を文字列で比較していた。線の実端点を計算して復帰を0.1 CSS px以下で判定するよう改めた。

```text
    Expected: "M 313.34783935546875 218.2608642578125 L 313.34783935546875 156.95654296875"
    Received: "M 313.34783935546875 218.2608642578125 L 313.34783935546875 156.95651245117188"
  1 failed
```

最後の横断点検で、履歴購読の明示的な管理資格エラーが一般的な利用不能として届くことを単体で再現した。古い購読の応答から新しいグラフは閉じない。

```text
AssertionError: expected "vi.fn()" to be called once with arguments: [ { kind: 'authentication_required' } ]
-     "kind": "authentication_required",
+     "kind": "unavailable",
      Tests  1 failed | 132 skipped (133)
```

最初の固定配布版では、初回配置が進めた改訂を旧テスト3件の固定値に織り込んでいなかった。ブラウザーが受け取った初期の確定改訂を基準とし、変更なしと保存一件につき一つ進む条件を保った。

```text
    Expected: 0
    Received: 1
    Expected: 1
    Received: 2
    Expected: 1
    Received: 2
  3 failed
  26 passed (3.3m)
smoke: fail (exit 1)
```

## 負の対照

描画座標の更新から線を測り直さない場合と、保存の結果不明から移動を再送する場合の失敗を個別に検出した。線と配置の修正後の固定候補e590ffe6で行い、両方の変更をソースと配布資産から復元した。後続の履歴購読修正はこの二つの動作を変更しない。

```text
    Error: expect(received).toBeGreaterThan(expected)
    Expected: > 1
    > 1606 |     await expect.poll(displacement).toBeGreaterThan(1);
  1 failed
    Error: expect(received).toHaveLength(expected)
    Expected length: 4
    Received length: 5
      1723 |     expect(reads()).toHaveLength(readBeforeUnknown + 1);
    > 1724 |     expect(moves()).toHaveLength(4);
  1 failed
```

## 固定配布版の起動と検証

```text
      Tests  156 passed (156)
  29 passed (3.4m)
bd2286090820d48f558b8e8ed5952285c938ecdc3f79ef9ef3638052ae0f2efa  /workspaces/sodashiitsu-rust/target/release/soda
15899e27427d2e8cbc90dbb7f88b8578e6226fdabe1c68fca2c2f19228380628  /workspaces/sodashiitsu-rust/target/release/sodactl
988eeedd6bde7e8e3dd8682eaccacb783122a5a35b4d469068b56d92d7812995  web/dist/assets/app.js
066c008b57701b8b7325124ae51380f7f5d32b7635f019451c4cfcf8e00ed88d  web/dist/assets/app.css
smoke: pass (exit 0)
```

## 独立レビュー修正後の最初の固定版

配置から一覧に切り替える瞬間に旧SVGが残り、座標の試験が新しいカードのDOM要素を取得する前に終了した。両カードが描画されるまで再観測し、端点が境界上にある条件を維持する。

```text
    Error: locator.evaluate: TypeError: Cannot read properties of null (reading 'getBoundingClientRect')
  1 failed
  30 passed (3.6m)
smoke: fail (exit 1)
```

## 最終独立レビューの指摘に対する再検証

固定コミット `5df3f48a052bad1fc4ee0917da952b91cb21c144` で、単体156件と実Chromium31件の計187件が通った。Vueを再ビルドし、組み込んだ配布資産と一致することを確認した。

実行中の別画面で枠の対象タブを追加したときは、元座標が同じでも枠の移動を再送しなかった。現在のLinux操作で既存ペインの所属を直接変えられないため、別画面が保存した後の実WebSocketの読戻しにタブID変更を注入した。実際のブラウザーで元座標を保ったまま再送が0回になることを照合した。安全に再送する場合は、読戻し応答の改訂を一度だけ使った。狭い画面に切り替える試験では、両方の実カードが描画されてから線の境界を確認した。

```text
      Tests  156 passed (156)
  31 passed (3.6m)
21ad2c55fd560063f9b7c7d8019f913c06b46d434b9222043f2dfb2ffe5044df  /workspaces/sodashiitsu-rust/target/release/soda
15899e27427d2e8cbc90dbb7f88b8578e6226fdabe1c68fca2c2f19228380628  /workspaces/sodashiitsu-rust/target/release/sodactl
988eeedd6bde7e8e3dd8682eaccacb783122a5a35b4d469068b56d92d7812995  web/dist/assets/app.js
066c008b57701b8b7325124ae51380f7f5d32b7635f019451c4cfcf8e00ed88d  web/dist/assets/app.css
smoke: pass (exit 0)
```
