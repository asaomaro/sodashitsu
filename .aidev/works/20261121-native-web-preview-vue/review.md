# 独立点検 · Vueから手動ヘルパーのWebプレビューを開く

## Requirements

R1 should 4。起動情報の照合と期限の等号、認可と最初のアプリ読取りの区別、非表示・準備中取消・受理後閉鎖、Chromiumのループバック権限拒否に具体的な観測を追加した。

R2 should 1。製品は最初のアプリ読取りを確認し、試験は既知のHTMLでその結果を観測する。製品の条件に試験データの内容を含めないことを明記した。

該当箇所の独立再点検は残指摘0件。

## Design

R1 must 1、should 3。現在のフレームに発行したナビゲーションUUIDを要求・物理応答・受理の条件で照合する。起動情報と対象runの出所、追加管理操作と再送、権限拒否を具体化した。

R2 should 2。接続ごとに通常HTTPを閉じる現行の条件を明記した。受理の既存形で登録済みUUIDを照合する場合と、明示的な管理APIの受理条件を定義した。

該当箇所の独立再点検は残指摘0件。

## Architecture

R1 should 4。上流本文の正常終端と物理書出しの両条件、案件別の報告枠を回収する条件、Bの書出しとAの中継の認可境界、Bだけを切断した後の実観測を明記した。

Architecture R2の残指摘は0件。


## Tasks

R1 should 3。読取り完了前の受理拒否と完了後の受理、2xxでもアプリ文書の完了として扱えない応答、非表示・復帰・明示的な閉鎖を同じ上流で照合することを明記した。R2の残指摘は0件。

## タスク点検ログ

- T1 R1 must。Content-Lengthの最後のデータを上流のEndまで保持する。長さ0ではEnd後にヘッダーを送り、破損した終端では完了を記録しない。既存Lengthなしの正常終了も保持する。
- T1 R1 should。通常HTTPとアプリWSで予約Refererを上流から除外する。iframeのナビゲーションだけを完了候補として扱う。

最後のデータを上流のEndより前に送った出力。

```text
running 1 test
test web_preview::gateway::transport::tests::only_a_completed_current_iframe_navigation_reports_its_opaque_id ... FAILED

failures:

---- web_preview::gateway::transport::tests::only_a_completed_current_iframe_navigation_reports_its_opaque_id stdout ----

thread 'web_preview::gateway::transport::tests::only_a_completed_current_iframe_navigation_reports_its_opaque_id' (196552) panicked at crates/sodactl/src/web_preview/gateway/transport/tests.rs:471:13:
assertion `left == right` failed
  left: None
 right: Some(00000000-0000-0000-0000-000000000207)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    web_preview::gateway::transport::tests::only_a_completed_current_iframe_navigation_reports_its_opaque_id

```

アプリWSで予約Refererを除外しなかった出力。

```text
running 1 test
test web_preview::gateway::transport::tests::gateway_forwards_post_early_sse_and_typed_websocket_on_the_same_control_socket ... FAILED

failures:

---- web_preview::gateway::transport::tests::gateway_forwards_post_early_sse_and_typed_websocket_on_the_same_control_socket stdout ----

thread 'web_preview::gateway::transport::tests::gateway_forwards_post_early_sse_and_typed_websocket_on_the_same_control_socket' (196795) panicked at crates/sodactl/src/web_preview/gateway/transport/tests.rs:81:17:
assertion failed: params["headers"].get("referer").is_none()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'web_preview::gateway::transport::tests::gateway_forwards_post_early_sse_and_typed_websocket_on_the_same_control_socket' (196795) panicked at crates/sodactl/src/web_preview/gateway/transport/tests.rs:167:42:
called `Result::unwrap()` on an `Err` value: Http(Response { status: 502, version: HTTP/1.1, headers: {"cache-control": "no-store", "referrer-policy": "no-referrer", "x-content-type-options": "nosniff", "content-length": "0", "date": "Sat, 21 Nov 2026 20:50:27 GMT"}, body: Some([]) })


failures:
    web_preview::gateway::transport::tests::gateway_forwards_post_early_sse_and_typed_websocket_on_the_same_control_socket

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 87 filtered out; finished in 1.17s
```

T1 R2の残指摘は0件。CLIの88件と実Chromium・実OpenSSHでの手動ゲートウェイ回帰が通過した。

- T2 R1 should。実OpenSSHのBで `read:true` の応答を対象WSの物理送出直前に保留した。実SSHを切り、旧応答がブラウザー側に届かず、同じAのアプリWSとPTYが往復を継続することを確認した。
- T2 R1 should。ヘルパーの実制御WSに報告を通し、確定拒否で一件だけ回収する。次の同案件と別案件の報告を確認した。
- T2 R2 should。制御WSで最初の報告を受けた時点で、応答を返す前に実キューの先頭UUIDを観測する。応答前に回収した場合は次のUUIDを誤って観測して失敗した。

```text
test web_preview::helper::session::tests::a_definitive_readiness_reply_retires_only_one_observation ... FAILED
assertion `left == right` failed: queue head before the remote reply
  left: Some(00000000-0000-0000-0000-000000000009)
 right: Some(00000000-0000-0000-0000-000000000008)
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 88 filtered out; finished in 0.03s
```

T2の該当箇所の独立再点検は残指摘0件。プロトコル22件、サーバーの対象2件、CLI89件、通常と送出保留付きの実Chromium・実OpenSSHゲートウェイで確認した。

- T3 R1 should。発行したClientも接続の検査に含める。同じepochの別Clientには取得も取消も出さない。
- T3 R1 should。制御レーンで待つ間のscope入替えと、実ソケット再接続後の古い応答とを別々に試験した。
- T3 R2 should。旧ハンドラーを保持し、再接続先で取得を待っている間に旧応答を配信した。旧応答で新接続を閉じず、現行の応答だけに対応することを確認した。

T3の該当箇所の独立再点検は残指摘0件。Vueの型検査とClientの92件が通過した。

- T4 R1 should。受理済み依頼を元の管理WSで照合し、候補停止・失効時は非表示中でも該当iframeを外す。
- T4 R2 should。受理後の照合タイマーをペイン選択時に再設定しない。実PTYから候補を停止し、二つのペインを交互に選ぶ試験を追加した。

タイマーを取り直したビルドの出力。

```text
AssertionError: {'operation': 'vueRevokeWhileSwitching', 'type': 'AssertionError', 'trace': ['switching panes extended the revoked preview indefinitely']}
```

T4の該当箇所の独立再点検は残指摘0件。配布Vueを再生成し、管理HTMLと隔離フレームのCSPを5件で確認した。

T5は配布済みVueをChromiumで操作した。候補登録・準備中取消・認可済みで応答保留・他Windowの成功と現行502・同じ表示の復帰・候補失効・権限拒否をブラウザーのDOMと送受信で確認した。Bだけ実OpenSSHを切り、Bのiframeと上流を回収し、Aの同じアプリWS、端末の接続・pane・runで操作を確認した。

- cross R1 should。現行iframeが502になった後、別iframeも認可済みブートストラップから固有UUIDで遷移した。実ブラウザーが送る予約Refererとiframe種別を検査し、他iframeの2xx表示後も現行の読取り結果がfalseで、受理なしを確認した。
- cross R1 should。ブラウザー観測を同じWSオブジェクトと管理要求で照合し、認可204、期待UUIDの登録、実アプリ200、同じ要求の `read:true`、一件の受理、結果の順序を記録した。

- cross R2 should。502と別iframeの試験を実OpenSSHのBへ移した。既存の実SSH試験の観測点で、別iframeのUUIDを載せたヘルパーの要求と、同じ接続・同じIDのBの拒否応答を照合した。その後のブラウザーの現行UUIDがfalseで、受理が送られないことを確認した。

発行Clientを検査しなかったT3の負対照。

```text
FAIL  tests/client.test.ts > current preview application and navigation > never accepts the preview connection of another client with the same epoch
AssertionError: expected Error: invalid current protocol to match object { code: 'stale_connection' }
```

横断の該当箇所の独立再点検は残指摘0件。

## 最終レビュー R1

- [must] 空のHTTP 200に上流 `frame-ancestors 'none'` が付く場合、Chromiumが `ERR_BLOCKED_BY_RESPONSE` とエラー文書を観測した後も、`read:true` と `view_opened` に進む。上流CSPを保持したまま、親の埋込みを拒む応答で受理しない。 — 根拠: `crates/sodactl/src/web_preview/gateway/transport.rs` の `observe_response`、`web/src/components/PreviewViewer.vue` の `appLoaded` [conv:e2e-observe-browser]

R1の修正。最終アプリ応答の強制CSPで親Originを許さない場合と、インライン出力以外のContent-Dispositionでは、物理書出しを読取り完了として報告しない。アプリのヘッダーは転送する。修正前の実Chromiumでの誤受理と、条件だけを外して失敗したゲートウェイ試験を `test-result.md` に記録した。

## 最終レビュー R2

- [should] Chromiumで埋込み拒否を観測しても、試験が最初の読取り確認後に表示を閉じるため、遅れて届いた読取り完了・受理を見落とし得る。同じ画面で失敗表示が確定するまで待ち、読取り完了と受理が無いことを確認する。 — 根拠: `web/tests/preview-gateway-browser.mjs` の `vuePolicyBlocked` [conv:e2e-observe-browser]

R2の修正。拒否を観測した後、製品の期限まで現行の依頼を保持した。失敗画面、同一WS上の同一依頼の閉鎖、全回の `read:false`、受理なし、iframeの回収を一続きに観測する。

## 最終レビュー R3

R2の是正差分のみを独立確認した。許可されない埋込みを失敗画面まで実ブラウザーで観測し、同じ管理WSと現在の依頼を照合した。残指摘0件。
