# 試験結果 · Vueの確定改訂の反映

固定候補 `ba0ab3e0721aae640f88462be3815e16641f8f7a` を隔離作業ツリーでVueから再ビルドし、配布版と同じ資産で単体159件とChromium35件を確認した。

- AC1。登録・解除の実WebSocketの順、現行購読と退役ID、通常管理と別機器の区別を検証した。閉じて再度開いた実画面で古い結果不明通知を受けても、配置の読取りを増やさなかった。
- AC2。二つのChromiumで実際に保存した座標と線を手動更新なしで反映した。反映先の配置読取りは改訂ごとに一回で、移動元は既に確定した座標を追加取得しなかった。
- AC3。結果不明と同一改訂の確定がドラッグの間に続いても、操作を終えたあとで確定を一回読んだ。意図した受信順を再現するため、既存の通常管理WebSocketの実購読IDを使い、ブラウザーの現在のハンドラーへ対象の二フレームを渡した。
- AC4。編集中の文面とフォーカス、実座標、取消と移動再送の回数、現行資格で閉じる境界を確認した。右方向キー、ポインター、Escape、PTYへの入力復帰を使った。
- AC5。現在の確定通知を落としたとき、相手の線が停止表示にならずに失敗した。古い購読のIDを受けたとき、新しい画面の読み取りが余分に発行される試験に失敗した。ソースを復元し、改訂を固定して通常版を再検証した。

## 配布版

```text
      Tests  159 passed (159)
  35 passed (4.1m)
3af4c70bb8780fd0515b5bef9bcb22e46fdb876bd4bc4d1bc912aaadba3c2eae  /workspaces/sodashiitsu-rust/target/release/soda
2120e1524d23ee92a40b39079cb62fc538a3adb3f04dc099a20b8cf252ffd3cd  web/dist/assets/app.js
f2cb586db0eb814bb21320ff449f7ac52d1cd87bb4125a253590564a93597bee  web/dist/assets/app.css
smoke: pass (exit 0)
```

## 負の対照

```text
negative control no-notification: detected
negative control old-subscription: detected
control-old-subscription.log:    Expected length: 3
control-old-subscription.log:    Received length: 4
control-old-subscription.log:  1 failed
control-no-notification.log:    Expected: "true"
control-no-notification.log:    Received: "false"
control-no-notification.log:  1 failed
```

## 独立レビューの修正前の出力

旧候補に回帰試験だけを加え、旧候補と同じ資産を埋め込んだ実バイナリのChromiumで再現した。

```text
review-pointer-negative.log:    Error: expect(locator).toHaveCount(expected) failed
review-pointer-negative.log:    Expected: 0
review-pointer-negative.log:    Received: 1
review-pointer-negative.log:    Error: expect(locator).toHaveCount(expected) failed
review-pointer-negative.log:    Expected: 0
review-pointer-negative.log:    Received: 1
review-pointer-negative.log:  2 failed
review-negative.log:    Error: expect(locator).toBeFocused() failed
review-negative.log:    Expected: focused
review-negative.log:    Received: inactive
review-negative.log:    Error: expect(received).toBeGreaterThan(expected)
review-negative.log:    Expected: > 40
review-negative.log:    Received:   40
review-negative.log:  2 failed
```

## レビュー修正後の固定版の初回確認

固定候補 `e2b69f1e` の単体159件、Chromium38件が通過した。配置を最初に取得できなかった一覧で設定の確定改訂を受け、不要な配置取得と一覧再取得が発行された試験を差し戻した。

```text

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: 1
    Received: 3

      233 |   const reads = () => observed.filter(method => method === 'graph_read').length;
      234 |   const fallbackReads = reads();
    > 235 |   expect(fallbackReads).toBe(1);
          |                         ^
      236 |   await openButton(page).click();
      237 |   await expect.poll(() => observed.filter(method => method === 'graph_arrangement_get').length).toBe(2);
      238 |   await expect(graph(page)).toHaveCount(0);
        at /tmp/soda-vue-revision-refresh-acceptance.rCKrJd/tree/web/tests/graph-local.spec.ts:235:25
  1 failed
    tests/graph-local.spec.ts:203:1 › a known placement read failure leaves the list usable, and an auth error retires the graph
  38 passed (4.4m)
smoke: fail (exit 1)
```

## 初回の取得失敗時の負の対照

修正前の固定版で、一覧の初回応答と、実際に登録した購読への結果不明の順を固定した。一覧を二度取得したことを試験が検出した。

```text
    Error: expect(received).toBe(expected) // Object.is equality
    Expected: 1
    Received: 2
  1 failed
```

## 修正後の固定配布版

候補 `cc6cf188cbfe49f80e8da8edeefa5a96c8b93610` は単体159件とChromium39件の計198件が通過した。実Chromiumで表示範囲のフォーカス、閾値前から続くドラッグ、マウスとタッチの短い選択、配置が無い一覧で結果不明を受けた場合の一回の一覧取得を照合した。

```text
      Tests  159 passed (159)
  39 passed (4.5m)
41819a2941674080aca2f4edf3e17b3c2a9b8bc466d90a973abe724c67566ea0  /workspaces/sodashiitsu-rust/target/release/soda
53247ac08a92eaf44e272a992a799538ea2a71a2a2446260fdd9af18fac192e0  web/dist/assets/app.js
87323ce1186b91317067c9cdbae64f60c8f72757e481a277879f0fb65ce55137  web/dist/assets/app.css
smoke: pass (exit 0)
```

## 背景のパンと一覧選択の修正前の出力

固定候補 `cc6cf188` の実配布版に回帰試験だけを足した。

```text
    Error: expect(received).toBe(expected) // Object.is equality
    Expected: "translate(169px, 200px) scale(1)"
    Received: "translate(89px, 155px) scale(1)"
    Error: expect(locator).toHaveCount(expected) failed
    Expected: 0
    Received: 1
  2 failed
```

## 背景のパンと一覧選択を含む固定配布版

候補 `e3268531bc84d3b434d20671e8ebf9fdcc86c71c` の単体159件とChromium41件の計200件が通過した。背景のパンを終えた後も位置を保ち、狭い画面では受動取得の応答前にクリックで端末を選択した。遅い応答を戻した後に開き直し、確定した停止線と選択可能な現在のカードを確認した。

```text
      Tests  159 passed (159)
  41 passed (4.7m)
e100c76e09e1359339f09e088ff75e6524fe58723987d62b0e4e2ffdf53ba9dc  /tmp/soda-vue-revision-refresh-acceptance.rCKrJd/soda-fixed
3669ba075e0bd7294fa0f2476fdbf5fa022a5e339e20a145a1afc5ccbd5f42b2  web/dist/assets/app.js
0df8e80bccb88e90020dabda299e79bd69412f86184dfa86d17a7ab8fb1a4cff  web/dist/assets/app.css
smoke: pass (exit 0)
```

## 購読の遅延とフォールバック復旧の修正前の出力

固定候補 `e3268531` の単体と実Chromiumに新しい回帰試験を加えた。

```text
 FAIL  tests/client.test.ts > keeps the physical connection through a retired revision registration and removal timeout
AssertionError: expected 3 to be 1 // Object.is equality
- 1
+ 3
 FAIL  tests/client.test.ts > reports a slow current revision watch and accepts its late registration on the same socket
AssertionError: expected 3 to be 1 // Object.is equality
- 1
+ 3
 Test Files  1 failed (1)
    Error: expect(locator).toBeVisible() failed
    Expected: visible
    Error: element(s) not found
    Error: expect(locator).toBeVisible() failed
    Expected: visible
    Error: element(s) not found
    Error: expect(locator).toBeVisible() failed
    Expected: visible
    Error: element(s) not found
    Error: expect(received).toBe(expected) // Object.is equality
    Expected: true
    Received: false
    Error: expect(locator).toBeFocused() failed
    Expected: focused
    Received: inactive
  5 failed
```

## 購読修正後の初回の配布試験

候補 `8b8e7121` の単体161件と実Chromium44件は通過した。最初の購読応答が未読込みでも、その後の通知と配置取得で確定する正しい順序を、既存の2試験が初回から確定であると仮定したため差し戻した。

```text
    Expected: "current"
    Received: "unread"
    Expected: "current"
    Received: "unread"
  2 failed
  44 passed (5.3m)
smoke: fail (exit 1)
```

## 最終候補での購読と一覧の復帰

固定候補 `da968f610097291ee09e5acac27b014eb02be52f` では、前候補と製品ソース・配布バイナリの同一性を確認した。単体161件と実Chromium46件を合わせ、計207件が通過した。初回未読込みを扱う二つの試験を固定候補で再実行した。

```text
      Tests  161 passed (161)
  44 passed (5.3m)
  2 passed (6.9s)
1c31406507968a68a94cb8fc5c0589ea23f26594a776103f817006a81f091645  /tmp/soda-vue-revision-refresh-acceptance.rCKrJd/soda-fixed
9d85fef8718a5469a72e4b14785b3b5e79e1eacb45ba4d461759818c2cf61bc1  web/dist/assets/app.js
smoke: pass (exit 0)
```

## 一覧の応答を待つ間の結果不明の負の対照

固定候補 `da968f61` の配布バイナリへ新しい試験だけを適用した。ブラウザーで初回配置を失敗させ、実サーバーの一覧応答を保留したまま現役購読の不明通知を届けた。一覧応答を解放しても配置の画面が復帰せず、8秒後に失敗した。ログは `/tmp/soda-vue-revision-refresh-acceptance.rCKrJd/list-inflight-negative.log`。

```text
    Error: expect(locator).toBeVisible() failed

    Locator: getByRole('dialog', { name: '連携グラフ', exact: true }).locator('.placement-viewport')
    Expected: visible
    Timeout: 8000ms
    Error: element(s) not found
```

試験の厳密な型検査は前候補の `findLast` が現行の対象ライブラリにないことも報告した。既存の対象ライブラリで使える処理に替え、読み取る最新の改訂は同じにした。

厳密な Vue 型検査と配布資産のビルドは通過した。

## 一覧待ちの読戻しを含む固定版の検証

固定候補 `9edef83e` を外部worktreeで厳密に型検査し、生成したVueの配布資産と登録済み資産が同じであることを照合した。同じ候補の配布サーバーでWeb単体161件、実Chromium47件、計208件が通過した。実一覧の応答を保留している間の結果不明の読戻しも実Chromiumで復帰した。通常PTY、ドラッグ、線の下書き、フォーカス、旧購読の順序を含めて再検証した。

```text
      Tests  161 passed (161)
  47 passed (5.1m)
69e1e8ceb7e743cfc7f70e62c75f7616015e3f78f968e5e48a57cb3d1b78bb90  soda
e216d6a8c066f1f3aba8e24bbab816fb0fe8d31d49f4c364a3afbdcc15c08eb6  web/dist/assets/app.js
53f71dad1bf79a4870c27db69b4288abf1c0ad6b506e2a3c0cdea35dcd762056  web/dist/assets/app.css
smoke: pass (exit 0)
```
