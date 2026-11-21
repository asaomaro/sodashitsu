# タスク · エージェント会話の受取りとPJ保存

## 実装方針

固定TypeScript版の受取り検査と公開物を参照し、既存Rustの書き出し、記録検証、作業メモ、接続を再利用する。プロトコル、記録検証、公開、所有、WS結線、実OpenSSHを順にコミットする。

## タスク

- [x] T1: 共通マニフェストの受信型と受取り3要求を実装する。
      対象: `crates/protocol/src/agent_transfer.rs` と `agent_transfer/tests.rs`。 [固定版と現行型](research.md#typescriptの処理と試験入力)
      依存: なし
      AC: AC1, AC2
      点検: 型と上限を独立点検。実書き出し値を型に通し、上限ちょうどと超過、メモの予約名・重複と順序、種類・UUID・未知キー、非canonicalのbase64を確認する。開始返却用経路の相対パスを確認する。
- [x] T2: 匿名FDのデータ範囲を、書き出しと同じJSONLとSHA-256で検証する。
      対象: `crates/agent-usage/src/{lib.rs,source.rs,source/export.rs}` と記録の既存fixture。 [検証の共有](design.md#依拠する既存の事実)
      依存: T1
      AC: AC1, AC2
      点検: データ検証を独立点検。固定版の両エンジンの入力、64KiBとUTF-8境界、未完の末尾、元と一致するSHA-256を検証し、長さ・別会話ID・不正JSONL・UTF-8・SHA-256違いと無関係なメモ領域の取り込みを拒否する。書き出し側の既存結果も確認する。
- [x] T3: 設定済みPJに複数の完成ファイルを非上書きで公開する。
      対象: `crates/persist/src/file` の親FD・操作状態と新規公開処理、`runtime/work_binding/{transaction.rs,memory/directory.rs}`、新規 `work_transfer/archive.rs`。 [公開の構造](architecture.md#状態と同期の順)
      依存: T2
      AC: AC1, AC2, AC3
      点検: 保存・物理同一性・所有を独立点検。全ファイルが一度に公開され、既存名への衝突、準備先の差し替え、最初の物理確認から公開受付までと受付後から最後の確認までにそれぞれPJを物理差し替えして旧・新両方に完成物が出ないこと、公開受付前の取消、公開後に親同期だけ失敗した場合、未知ファイルを維持する場合を確認する。既存の作業メモの一覧・本文・件数枠も確認する。
- [x] T4: 受取りの資源順・位置・所有WS・寿命と共通四枠を管理する。
      対象: `runtime/work_transfer.rs` と新規 `work_transfer/import.rs`、既存 `OperationPool` と `Owner`。 [所有の構造](architecture.md#責務と依存)
      依存: T1, T2, T3
      AC: AC2, AC3
      点検: 状態・期限・所有を独立点検。正しい位置への再送、急いだ完了後の継続、開始10秒・片4秒・完了30秒と転送の5分期限のうち先に到達した期限による異なる応答、実I/O後の失敗と索引、取消した実I/Oの回収前の5件目拒否と実回収後の新規受付、共有枠に検証済み書き出しを含む試験。確定済み処理の結果は参照の欠落で放棄しない。
- [x] T5: 通常WSとA中継Bの入力・返信経路を結線する。
      対象: `runtime/ws.rs`、`runtime/ws/transfer.rs`、`runtime/http.rs`、`runtime/http/machines/relay.rs`、`runtime/machines/proxy/websocket.rs`、実WSの結合fixture。 [WSの契約](design.md#インターフェース--データ構造)
      依存: T4
      AC: AC1, AC2, AC3, AC4
      点検: 役割・選択・入力枠を独立点検。通常の二つのWS、最大の正しい片、同じ長さの不正メソッド・不正型、Bの物理Peer、受付後の応答喪失と既存のPJファイル読取り、同期失敗のエラーと完成物を観測する。
- [x] T6: A/B実OpenSSHで片転送・保存・切断を検証し、操作手順を記載する。
      対象: `scripts/smoke` の既存agent-session-export fixture、`docs/agent-reports.md`、 `test-result.md`。 [隔離実機の確認](design.md#受け入れ基準との対応)
      依存: T5
      AC: AC1, AC2, AC3, AC4
      点検: crossで確認する。別作業ツリーのコミットからreleaseを作る。A→Bの実SSHフレームで最大の正しい片を通し、同じ大きさの他メソッドと非canonical片がBに届かないことを観測する。Bの保存とAの非保存を確認し、Bの全片検証後で公開受付直前に到達した通知を待って物理Peerを切り、再選択したBで旧IDの要求拒否と公開済みの件数不変を別々に観測する。
- [x] T7: A中継で不正な大きい片を検出した場合、同じ受領IDと位置で再送できるようにする。
      対象: `runtime/ws.rs`、`runtime/machines/proxy/websocket.rs`、`scripts/smoke_agent_import.py`。 [最終R1](review.md#独立最終レビュー-r1)
      依存: T6
      AC: AC2, AC4
      点検: 実中継の受信枠、単一の書き手、Aの選択と物理権限を独立点検。実OpenSSHで開始済みのBに非canonicalの大きい片を送り、Aから同じ要求IDに入力エラー、Bへの本文なし、同じ受領ID・位置で再送成功、完成物を観測する。
