# 検証記録 — 操作元への起動依頼

## T1 依頼のwireと状態遷移

既存を含むsodashitsu-tasksのRust32件が通過した。5操作、入力の未知・重複欄、UUID、claude/codexの種類、秘密の形と非公開、状態遷移と100件の一覧上限を照合した。

## T2 台帳と所有者

実サーバー、実PTY、通常ログインのCallerGrant、実クライアント登録を使った3テストが通過した。再送の重複排除、同じペインで保留は一件、単調時計での期限、二つの接続による同時引受、他の接続からの結果拒否、別runtimeの資格拒否、物理PJと設定の差し替え、明示拒否を確認した。

## T3 HTTPと実WebSocket

デバッグビルドの実HTTP試験2本が通過した。二つのログインが開いた実WebSocketで同時に引受し、片方だけが成功した。同じログインの接続照合、異なる引受接続での結果拒否、秘密を含まない公開結果、現行PTYの継続と保存内容の一致、接続終了後の再利用拒否、過大本文の413、正常再起動後に空の一覧を確認した。

## T4 実起動

デバッグの実sodaを隔離したプロジェクトとポートで起動し、通常の設定変更APIでPJを登録した。実PTY、二つの通常ログインのWS、同時引受と引受の再配布拒否、結果報告、拒否、ログアウト、ペイン停止と再起動、保存状態の不変、プロジェクトへの書込みがないことを確認した。別の起動試験では実Unixブリッジ由来の参照を404で拒否した。

## 負対照と配布用

製品コード `62df0e1` を外部worktreeに固定し、結果報告の引受接続照合と、claimedからの再引受拒否を個別に無効にした。別の実WebSocketからの報告が200になり、再引受が可能な場合は二つの実WebSocketがともに200になる失敗を観測した。各変異を復元した。[別の接続](negative-foreign-finisher.log) [二重引受](negative-double-claim.log) [検証情報](negative-operator-requests.json)

コミット `1897f79` を専用HOME・外部worktree・専用ビルド先に固定した。3回目の `aidev smoke 20261119-native-operator-requests` はRust732件と実起動2本が通過し終了コード0。外部worktreeの追跡状態は清浄、恒久smoke設定44本の元バイト列を復元した。[生出力](external-operator-requests.log) [検証情報](external-operator-requests.json)

同一コミットの初回はRust732件と実起動の起動依頼が通り、既存ブリッジfixtureの起動直後のスレッド数の検査で失敗した。ブリッジだけを同じ配布用バイナリで16回繰り返して再現しなかった。2回目は既存のタスクI/O所有テストが一件失敗し、ブリッジには到達しなかった。どちらの試験も3回目は変更無しで通過した。失敗の出力を保存した。[初回](external-operator-requests-first.log) [2回目](external-operator-requests-second.log)

## 最終レビュー指摘の再検証

デバッグ用の対象9件が通過した。実WebSocketを保持する別HTTPの引受をworkerで止め、WebSocketだけを閉じると応答が401となり、workerが終了して全枠が回収される。その後の新しい通常接続で同じ依頼を引き受けられた。並行する物理照合2件の実workerを確認して3件目を拒否し、停止後は2件を取り消して終了した。実台帳に相異なる100件を保持したまま101件目を拒否した。既に引き受けた依頼は正しいclaimがあっても10分の締切で報告を拒否した。

製品 `cbcceb4` を専用HOME・外部worktree・専用ビルド先に固定して再検証し、Rust736件と実起動2本が通過した。外部worktreeは追跡差分なし、恒久smoke設定44本を元のバイト列に戻した。[配布用再検証](external-operator-requests-r2.log) [検証情報](external-operator-requests-r2.json)

同じ製品コミットの別worktreeで、物理照合中にWebSocket終了を受け取る分岐だけを外した。実WebSocketを閉じても引受HTTPが時間内に終了しない失敗を観測し、差分を復元した。[負対照の生出力](negative-websocket-active-disconnect.log) [検証情報](negative-operator-requests-r2.json)
