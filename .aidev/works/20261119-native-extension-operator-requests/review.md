# レビュー記録 — 拡張から操作元への起動依頼

## 文書の点検

要件、構造設計、作業計画は指摘0件。設計R1で一覧のページ遷移と既存実装の参照が不足しており、R2で修正した。受け入れ基準は5件すべてに対応する。

## タスク点検ログ

### T1

CHECK: ok
FINDINGS: 0

要求と状態の型を確認した。相対名・エンジン・入力上限、応答に本文や引受値が無いこと、単一ワークスペースでのID順とページ境界を単体4件で確認した。

### T2

CHECK: ok
FINDINGS: 0

既存タスクと共有する待ち・準備枠と実行世代の容量で依頼を所有する。現行の拡張とアプリから、物理PJに固定した指示を一回保持する。Rust3件でBにCLIがない場合、内容変更後の重複、別実行世代、物理PJの差し替え、取消・期限・既存枠の共有を確認した。

### T3

CHECK: ok
FINDINGS: 0

現在の物理プロジェクトと通常認証でページを表示する。拒否では実WebSocketと同じCookieを確認し、終了した依頼のプロジェクト識別は本文を回収した後も保持する。実sodaと拡張プロセス5依頼で、4件＋1件のページ、無資格と別Cookieの拒否、再照会、物理PJ差し替え、保存済みセッションの不変を確認した。

### T4

CHECK: ok
FINDINGS: 0

RustとNodeのSDKで型・実行世代の対象・結果ID・公開欄を相関し、未提供のメソッドと不正値を送らない。Rust10件、Node65件とTypeScript型検査、実Rust/Node拡張が同じサーバーと通常HTTP・WSを使う2件が成功した。

### cross R1

CHECK: ok
FINDINGS: 0

NDJSONの現行資格、指示の一回読取り、共有枠と取消・期限、通常HTTPの物理PJと現在のアプリ、SDKの同じ受付IDが結び付くことを確認した。通常の一覧には指示本文や起動権限を出さない。

## R1 — 独立最終レビュー

CHECK: findings
FINDINGS: 5

- [must] Sourceの一時的な公開競合が準備前または読取り後に起きると、準備が終わっても依頼がpreparingに残る。失敗を記録し、競合を制御した試験を行う。根拠 crates/server/src/runtime/tasks/operator.rs:54 [conv:-]
- [must] 旧依頼と同じ要求を再送するとき、別の準備済み依頼のUUID順で結果が変わる。同一要求を優先する。根拠 crates/server/src/runtime/tasks/operator.rs:139 [conv:-]
- [must] 非LinuxでもコンパイルされるモジュールからLinux限定のWebSocket資格検査を参照している。入口と同じ条件にする。根拠 crates/server/src/runtime/tasks/operator.rs:319 [conv:-]
- [must] 拡張のファイル読取りと通常HTTPから状態保存の2枠を使い切ると、通常ログインの保存がエラーでサーバーを停止させる。有界な別のI/O所有を使う。根拠 crates/server/src/runtime/tasks/operator.rs:382 および crates/server/src/runtime/storage.rs:418 [conv:-]
- [should] 通常HTTPが物理ディレクトリの置換を観測したあとも古い依頼と本文を保持するため、元のディレクトリを戻すと再表示される。照合時に失効させる。根拠 crates/server/src/runtime/tasks/operator.rs:275 [conv:-]

### T7

CHECK: ok
FINDINGS: 0

準備終了の記録、UUID両順の再要求、通常HTTPで物理変更を観測した後の復元、Linux限定入口を確認した。

### T8

CHECK: ok
FINDINGS: 0

二枠の封鎖、通常認証の持続、切断した読取りの実workerを待つ終了処理を確認した。

## R2 — 独立最終レビュー

CHECK: findings
FINDINGS: 2

- [must] 設定したディレクトリを通常ファイルやループするリンクに置換したことが検出されても、物理失効に分類されない。復元後に古い依頼が再表示される。根拠 crates/server/src/runtime/tasks/operator.rs:448 と crates/workspace-files/src/fs.rs:13 [conv:-]
- [should] 5秒の期限の後も読取りworkerを待つため、HTTPの結果を返せず準備の終端も遅れる。workerが枠とリースを保持しているので、呼出側の結果を先に確定する。根拠 crates/server/src/runtime/tasks/operator.rs:488 [conv:-]

### T9

CHECK: ok
FINDINGS: 0

通常ファイルやループするリンクを使った復元、読取り期限を迎えてもworkerの枠と状態リースを保持する処理を確認した。

## R3 — 独立最終レビュー

CHECK: findings
FINDINGS: 2

- [must] 読み取り権限のないディレクトリへの置換は物理失効に分類されず、元へ戻すと古い依頼も復活する。根拠 crates/workspace-files/src/fs.rs:63 と crates/server/src/runtime/tasks/operator.rs:559 [conv:-]
- [should] 新しい有効なプロジェクトに置換した直後、旧依頼の保留が物理照合より先に新規受付を塞ぐ。根拠 crates/server/src/runtime/tasks/operator.rs:201 [conv:-]

### T10 R1

CHECK: findings
FINDINGS: 1

- [nit] 物理失効の利用手順のwire値を実装と同じtarget_changedへ修正する。根拠 docs/extension-tasks.md:81 [conv:-]

### T10 R2

CHECK: ok
FINDINGS: 0

既存の物理PJの失効、一度だけの新規受付の再照合、通常の一件制限、照合枠不足のtyped error、利用手順を確認した。

## R4 — 独立最終レビュー

CHECK: findings
FINDINGS: 2

- [must] 物理PJの変更を確定した後に、無関係なSource公開競合が来ると確定済みの物理失効を残せない。復元で古い保留が再表示される。一覧と拒否でも同様。根拠 crates/server/src/runtime/tasks/operator.rs:328、:388、:454 [conv:-]
- [should] 一覧が旧パスと新しいパスで受理した候補を別々に読み、旧パスの照合が新しい有効な依頼を失効させ得る。候補を同じ文書と論理パスに結び付けて保持する。根拠 crates/server/src/runtime/tasks/operator.rs:360、:388 [conv:-]

### T12

CHECK: ok
FINDINGS: 0

確定した物理失効を別の公開競合で失わないこと、実観測と同じ旧記録のみに適用すること、通常資格と明示拒否を再確認することを点検した。

## R5 — 独立最終レビュー

CHECK: ok
FINDINGS: 0

製品05e1442の物理観測と同じ依頼に限定した更新、公開と応答の境界、通常接続、実workerの終了、配布用868件と負対照を独立に確認した。
