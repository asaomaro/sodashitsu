# レビュー記録

## タスク点検ログ
T1 R1: CHECK: ok / FINDINGS: 0（multipane_ws_check）。

- [must][conv:-] T2 R1 client.ts:206/284/306: 大量hidden化で未ACK paneのunsubscribeが80ms×64後になり3秒期限超過。対応: 修正済。個別fix-only負対照とexact復元・90unit成功、実64pane切替はT4へ。
- [must][conv:-] T2 R1 client.ts:313/329: 一時status/subscribe失敗entryが残り同pane再選択で再取得しない。対応: 修正済。status/subscribe失敗再選択unitとfix-only負対照を追加。

- [must][conv:-] T2 R2 client.ts:288/306/330: status HTTP待ち中のhidden化はreconcileを塞ぎ、既存draining paneの優先解除も送れない。対応: status readをentry cancellationで中断/解放済み。fix-only負対照失敗・exact復元・91unitと関連4browser成功。T2点検上限2回に達したため、追加taskcheckは作らずcross/fresh finalで再点検する。
