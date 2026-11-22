# 検証結果 · 接続先マシンのWebプレビューを管理する

## 初回の固定候補

`6614d03f` の隔離したworktreeで、実ブリッジ8件と共通枠のテーブル試験1件が成功した。実OpenSSHとChromiumで管理ヘルパー、手動ヘルパーの両方を起動し、POST、SSE、アプリWebSocketを確認した。管理経路でBのペイン停止、Aのログアウトと操作WSの閉鎖を別々に行い、SSEとWebSocketが終わることを確認した。再接続後は旧証明と使用済み証明を拒否した。

## 起動確認

最終固定候補 `28df0af2` は本作業フォルダの外のクリーンなworktreeで起動した。遠隔機能11件と共通枠1件がリリース試験で通過し、実OpenSSH・Chromiumの管理経路と手動経路が続けて成功した。隔離スモークは4コマンド（`/tmp/soda-native-preview-fixed-28df0af2.log`）。

- AC1。Aの操作WS、Bの現行realmと表示、親Origin、発行済みの証明を照合した。以前の接続の証明、別操作WS、別の組、証明の再提出を拒否した。初回照会・開始の前、照会が成功した直後、Bの返答を出す前、Aの実送信の前を区別して検証した。
- AC2。Aの直接並行開始、実上流のPOST・SSEとテキスト・バイナリのWebSocket、BのPTY・PID・子プロセス集合を観測した。確認と起動の両方でそれぞれを混在32枠まで使い、同じWSの3件目・9件目と全体33件目を拒否した。Aの実TCP待受の回収保留中は拒否が続き、終了後は再受付した。
- AC3。Bの表示解除・ペイン停止・実OpenSSH切断と、Aの操作WS終了・ログアウトを別々に行った。旧開始の応答を抑止し、転送中のBの上流SSE・WSとAの該当待受を回収した。Aの別表示と既存PTYは動き続け、同じBの新規接続から再び開けた。

```text
managed remote preview smoke: owner revokes live B SSE and WebSocket
managed remote preview smoke: logout revokes live B SSE and WebSocket
managed remote preview smoke: run revokes live B SSE and WebSocket
managed remote preview smoke: Chromium authorization, POST, upstream and browser SSE closure, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A
managed remote preview smoke: concurrent direct starts, one proof consumption, later replay and pre-reconnect proof denied, fresh B generation and unwatch
preview gateway smoke: Chromium authorization, POST, upstream and browser SSE closure, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A
smoke: pass (exit 0, 4 本)
```

## 失敗の証跡

最初の採用後、照会前に解除する試験を前候補の配布バイナリで実行すると、旧表示の初回開始は `preview_not_found` となり、連携値の退役を通知しなかった（`/tmp/soda-native-preview-first-retirement-negative.log`）。

```text
    call(owner, "preview_helper_start", dict(request, viewer_id=former), error="preview_changed")
AssertionError: {'error': {'code': 'preview_not_found'}, 'id': 125}
```

共有枠を満たす最初の設定では、同一SSHリンクの16チャネル上限が先に適用された。Bの通常表示に1チャネル必要なため、実ループバック確認をB15件とA17件にして両方を含む全体枠を検査する（`/tmp/soda-native-preview-review-r1.log`）。

```text
probe: {"error":{"code":"capacity"},"id":1}
test result: FAILED. 10 passed; 1 failed; 0 ignored; 0 measured; 1160 filtered out; finished in 31.19s
```

全起動32枠のリリース試験では、Bの通常WSへの15件のWatchにアプリ登録と照会が続き、先に通常の管理要求の制限で閉じた。Watchの後に次の時間枠を待つよう修正した（`/tmp/soda-native-preview-fixed-15d1b74c.log`）。

```text
expected a JSON response, received Close(Some(CloseFrame { code: Policy, reason: Utf8Bytes(b"closed") }))
test result: FAILED. 10 passed; 1 failed; 0 ignored; 0 measured; 1160 filtered out; finished in 30.52s
```

Bの照会成功からAの待受開設までの期間に限って再照会しないように戻すと、Aが旧連携値を返し、再発行のRust試験が失敗した（`/tmp/soda-native-preview-probe-start-negative.log`）。変更を元のファイルへ戻し、バイト比較で一致を確認した。

```text
assertion `left != right` failed
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1170 filtered out; finished in 0.19s
```

## 未検証の穴

Linuxの実OpenSSHとChromiumで確認した。配布Vueからの自動起動と手動復帰、他OSの実機確認は別途必要。
