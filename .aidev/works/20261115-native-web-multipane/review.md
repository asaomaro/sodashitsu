# レビュー記録

## タスク点検ログ
T1 R1: CHECK: ok / FINDINGS: 0（multipane_ws_check）。

- [must][conv:-] T2 R1 client.ts:206/284/306: 大量hidden化で未ACK paneのunsubscribeが80ms×64後になり3秒期限超過。対応: 修正済。個別fix-only負対照とexact復元・90unit成功、実64pane切替はT4へ。
- [must][conv:-] T2 R1 client.ts:313/329: 一時status/subscribe失敗entryが残り同pane再選択で再取得しない。対応: 修正済。status/subscribe失敗再選択unitとfix-only負対照を追加。

- [must][conv:-] T2 R2 client.ts:288/306/330: status HTTP待ち中のhidden化はreconcileを塞ぎ、既存draining paneの優先解除も送れない。対応: status readをentry cancellationで中断/解放済み。fix-only負対照失敗・exact復元・91unitと関連4browser成功。T2点検上限2回に達したため、追加taskcheckは作らずcross/fresh finalで再点検する。

- [must][conv:-] T3 R1 PaneLayout.vue:44/64: 別splitterからpointer focusへ移る際、旧splitter blur cancelが新drag所有を消してsetPointerCaptureがTypeError。対応: focus後にdrag所有を設定するよう修正。別splitter focus→drag/取消とPTY非送信の実browser回帰を追加。fixだけ外してVue/Rust実再build→失敗→source/assets SHA exact復元→再build positive成功。

T3 R2: CHECK: ok / FINDINGS: 0（multipane_ui_check）。

T4 R1/R2: CHECK: ok / FINDINGS: 0（multipane_evidence_check）。R2はD10 program readiness fixtureとD11 observation reason修正を含む。

cross R1: CHECK: ok / FINDINGS: 0（multipane_cross fresh context）。T2 R2 status cancellationを含む横断所有・ACK・focusを点検。

cross R2: CHECK: ok / FINDINGS: 0（multipane_cross）。test R1で判明した選択修復前の空view/生存pane再生成を修正し、新差分を横断再点検。

## ラウンド1（2026-11-15T17:02:48.889392+00:00）
- [should][conv:-] web/src/resize.ts:39: 受理済みresizeの失敗がtab/zoomでhiddenとなった後にowner世代照合で通知されない。未送信job破棄と受理済み結果を分離し、元pane/runを付けて通知する。対応: codingへ差し戻し、captured pane/runで通知するよう修正済み。hidden/new-run unit2件と実HTTP保留browserを追加。fix-only負対照失敗→source/assets exact復元→93unit/関連1browser成功、fresh final R2へ（multipane_final fresh context）。

## ラウンド2（2026-11-15T17:12:45.046465+00:00）
CHECK: ok / FINDINGS: 0（multipane_final）。前ラウンドshouldの解消と修正差分を再点検。review通算 must0 / should1 / nit0（taskcheck指摘は別集計）。
