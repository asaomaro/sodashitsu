# レビュー記録: 別マシンの公開API・転送・CLI

## タスク点検ログ

### T1 R1
CHECK: findings
FINDINGS: 3
- [must] 現在の実ハンドルが Online 閲覧時の接続ID・peerと揃わないときにスコープを発行できる。 — 根拠: crates/server/src/runtime/machines/manager.rs:569 [conv:-]
- [must] open の JSON 配列を構造体が受け付ける。 — 根拠: crates/server/src/runtime/http/machines.rs:169 [conv:-]
- [must] manager の受付停止や保存先不整合のあとも新規 change を202にできる。既知の receiptは維持する。 — 根拠: crates/server/src/runtime/machines/operations.rs:131 [conv:-]

### T1 R2
CHECK: ok
FINDINGS: 0
phaseと実接続/peerの照合、strict object、現在の保存と受付の照合、既知 receipt の維持を再点検した。5つの負対照は実コンパイル後に指定FAILED、bytes/SHA復元済み。実 HTTPとOpenSSHの確認も通過。

### T2 R1
CHECK: findings
FINDINGS: 3
- [must] 取消・失効・期限切れの通常 Drop で、mux の未送信変更要求が B に届き得る。 — 根拠: crates/server/src/runtime/machines/proxy.rs:204、crates/server/src/runtime/bridge/mux.rs:134 [conv:-]
- [must] Content-Type のみで malformed JSON や任意の error code を既知結果にできる。 — 根拠: crates/server/src/runtime/machines/proxy.rs:243 [conv:-]
- [should] 実 SSH の試験を A/B 同一 UUID かつ別内容でも確認する。 — 根拠: scripts/smoke_machine_ssh.py:82 [conv:-]

### T2 R2
CHECK: findings
FINDINGS: 1
- [must] mux ローカルキューに受理しただけの bytes を送信済みと数え、物理送信前に破棄した場合でも502になる。 — 根拠: crates/server/src/runtime/machines/proxy.rs:224、crates/server/src/runtime/bridge/mux/driver.rs:157 [conv:-]
R1の3件は修正確認済み。R2の限定修正は物理 writer が DATA を開始したことのみを観測し、上限2のため cross/最終独立レビューで確認する。

### T3 R1
CHECK: findings
FINDINGS: 2
- [must] 自動 Pong が送信期限を経ずに滞留できる。Pong の flush も有界にする。 — 根拠: crates/server/src/runtime/machines/proxy/websocket.rs:227 [conv:-]
- [should] 別 B realm の実際の接続IDを当前の scope に送った場合も B で拒否することを確認する。 — 根拠: scripts/smoke_machine_ssh.py:143、scripts/smoke_machine_ssh.py:169 [conv:-]

### T3 R2
CHECK: ok
FINDINGS: 0
自動Pongの期限付きflush、別realmの実B接続ID拒否を確認。両点修正済み。実OpenSSH/native WS、関連122件、計3負対照が通過。

### T4 R1
CHECK: findings
FINDINGS: 4
- [must] 公開済みserialが同じでも、実catalog/managerが変わっていたら選択済み旧一覧を送ってはならない。 — 根拠: crates/server/src/runtime/machines/metadata.rs:132 [conv:-]
- [must] summaryと各行が位置指定のJSON配列を構造体として通す。 — 根拠: crates/server/src/runtime/machines/metadata.rs:421 [conv:-]
- [must] 通常のsummary TTL満了でも物理回線を閉じて端末利用者を巻き込む。寿命前にsummaryだけ更新する。 — 根拠: crates/server/src/runtime/machines/metadata.rs:517 [conv:-]
- [should] RealmClose発行だけでなく、BのRealmClosedと実channel終了までsmokeで確認する。 — 根拠: scripts/smoke_machine_ssh.py:249 [conv:-]

### T4 R2
CHECK: findings
FINDINGS: 2
- [must] 実 mux が閉じた後も manager のフェーズ通知までは旧 online 一覧が有効。 — 根拠: crates/server/src/runtime/machines/metadata.rs:106、crates/server/src/runtime/machines/manager.rs:1153 [conv:-]
- [should] realm 回収の相関に加え、同一物理接続への再購読で次の新しい実 summary チャネルが開くことを確かめる。 — 根拠: scripts/smoke_machine_ssh.py:252 [conv:-]
上限2のため、実 mux を閉じた直後の送信時照合と再購読後の実チャネル確認は cross と最終独立レビューで確認する。

### T5 R1
CHECK: findings
FINDINGS: 3
- [must] 明示した操作IDを毎回新しいruntime/revisionと組み、同一操作照合を失敗させるか再起動後に別操作を作る。 — 根拠: crates/sodactl/src/machines.rs:368 [conv:-]
- [must] HTTPのContent-Typeや確定エラーの形が不正でもcodeだけで拒否を確定し、確認用IDを捨てる。 — 根拠: crates/sodactl/src/machines.rs:292、crates/sodactl/src/machines.rs:440 [conv:-]
- [should] pane_idだけで欠落・重複のあるpane応答を正常扱いする。 — 根拠: crates/sodactl/src/machines.rs:59、crates/server/src/runtime/panes/snapshot.rs:80 [conv:-]

### T5 R2
CHECK: ok
FINDINGS: 0
元の起動・revisionを保持する操作ID、正確な応答形式と不明分類、pane応答の必須項目を修正した。3件の負対照と実OpenSSHの同一receipt確認が通過。

### cross R1
CHECK: findings
FINDINGS: 2
- [must] DATAを選んだ段階で物理送信と数えるため、先頭で0バイトのまま取り消すと結果不明になる。 — 根拠: crates/server/src/runtime/bridge/mux/driver.rs:157 [conv:-]
- [must] 一覧が実muxの終了を検査しても、発行済みPinの共通判定はlink actorの通知まで旧接続を許可する。 — 根拠: crates/server/src/runtime/machines/scope.rs:171 [conv:-]
実書き込みの同期pollと取消を同じmuxロックで直列化し、正の書き込み結果のみ記録する。linkの共通判定に実muxを加え、両側を回帰テストと負対照で確認した。

### cross R2
CHECK: ok
FINDINGS: 0
実muxの終了、取消と初回pollが競合した場合の境界を再点検済み。

## ラウンド 1 独立レビュー
- [must] 現行Bからの1 MiB超の状態応答・通知を転送が切断する。現行状態文書と端末の個別予算を両方維持する。 — 根拠: crates/server/src/runtime/ws.rs:542、crates/server/src/runtime/machines/proxy/websocket.rs:188 [conv:-]
- [must] 副作用を伴うB操作の「結果不明」が汎用503に変換されたとき、Aが確認済み扱いで中継する。区別できない送信後の5xxは不明として扱う。 — 根拠: crates/server/src/runtime/http.rs:439、crates/server/src/runtime/machines/proxy.rs:325 [conv:-]

## ラウンド 2 独立レビュー
CHECK: ok
FINDINGS: 0
R1の2件と、再試験で検出した共有回線の取消を限定再レビューした。大きな現行状態、変更の汎用5xxと読み取り結果の区別、0/途中/完全書込の番号と回線の所有を確認。親の15基準は引き続き設計・タスクに対応し、Vue・実別UID・全体性能の検証は別工程にある。

## ラウンド 3 独立レビュー
CHECK: ok
FINDINGS: 0

`f54b371..04ba6d3` の限定差分を再レビューした。チャネル開始確認前の503と送信後の502、HTTP/WS 共通の認証・物理ID判定、Vue の現行URL、負対照で旧物理IDが101になることと復元後の409を照合した。

## ラウンド 4 独立レビュー
CHECK: ok
FINDINGS: 0

`f14ed14..bf1eb21` の Linux 中継用の入場失敗だけを再点検した。通常HTTPの503と稼働中の正規の認証を維持し、停止・障害中の中継に確定の503を返すこと、関連7件と負対照を照合した。
