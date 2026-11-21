# タスク · 現在のエージェント会話の書き出し

## 実装方針

固定版で使う実記録と検査を移し、型、検証済みスナップショット、実I/Oの所有、通常とSSHのWSの順に接続する。各タスクの点検と検証後にローカルへコミットする。

## タスク

- [x] T1: 開始、片の読取り、公開メタデータの厳格な型を追加する。
      対象: `crates/protocol/src/agent_transfer.rs`、`crates/protocol/src/lib.rs`、既存の `agent_history` のUUIDと要求型。 [固定TypeScriptの契約](research.md#判明した事実)
      依存: なし
      AC: AC1, AC2
      点検: 型と上限を独立点検。32MiBの末尾と1バイト超、未定義の資源名、予約名、UUID、メタデータのメモ件数・各長さを受理と拒否の両方で照合する。base64は既存の規約を共有し、型が大きな本文を保持しないことも確かめる。
- [ ] T2: 現会話の記録候補と検査を共有し、匿名FDへ書けるコピーとメモ選択を作る。
      対象: `crates/agent-usage/src/source/{conversation.rs,claude.rs,codex.rs}`、`Record::still_named`、新しい書き出しモジュール。 [実装アンカー](research.md#実装アンカー)
      依存: T1
      AC: AC1, AC2
      点検: 記録の世代、SHA-256、匿名FD上の位置を独立点検。固定版の本文とメモを実ファイルに置き、32MiBちょうどと1バイト超、完結行だけのバイト列、別ID・不正UTF-8/JSON、Claudeの非文字列IDのみを拒否し正しい文字列との混在は受理する例、Codexの先頭IDは一致するが後続session_metaは別IDなので拒否する例、ファイル差替え、Claudeメモの上限・大小文字の重複・リンク除外を検証する。
- [ ] T3: 既存の状態ルートと有界I/Oから、一時FD・転送四枠・接続ごとの索引を所有する。
      対象: `crates/server/src/runtime/storage.rs::StateFiles`、`runtime/agent_usage.rs` の現在の報告参照、新規 `work_transfer`、`runtime/mod.rs` の終了経路。 [所有の境界](architecture.md#容量と順序)
      依存: T2
      AC: AC2, AC3
      点検: 取消・期限・寿命を独立点検。開始10秒の期限をまたいで実I/Oを止め、IDが登録されず、回収まで枠が戻らず、回収後に開始できること。別の開始で実I/Oを止めたまま切断し、5件目の開始が拒否されても既存IDの片は取得でき、物理回収後に5件目を新たに開始できること。別リースで同じIDを使えないこと、匿名FDを外部から見つけられないこと、要求の4秒が先・転送の5分が先を異なる結果で観測する。
- [ ] T4: 通常WSと選択中のSSHを通し、現在報告・物理接続と返信受付に登録を結ぶ。
      対象: `runtime/ws.rs`、`runtime/ws/{conversation.rs,history.rs}` と新しいWS運搬、`BindingScope::publish_report`、`ConnectionGrant`、`machines/proxy/websocket.rs`。 [同期公開](design.md#同期受付と回収)
      依存: T1, T3
      AC: AC1, AC2, AC3, AC4
      点検: WSと物理アタッチを独立点検。通常の二つのWSで復元・拒否を確認する。報告変更を試す。開始の同期受付に失敗すると当該の開始IDだけを戻し、受付後のフラッシュ失敗では当該WSを閉じてその接続の転送をすべて戻す。片を整形した後の送信直前に接続を失効させ、旧本文が届かないことを観測する。Bの最終受け付けとAの復路をそれぞれ止め、切断と旧ID・新規IDを検証する。各片を実通信で読み、pingと既存の小さい要求を確認する。
- [ ] T5: API手順と隔離OpenSSHの配布版smokeを追加する。
      対象: `docs/agent-reports.md`、`scripts/smoke`、専用のOpenSSH fixture、`.aidev/config.yml`。
      依存: T4
      AC: AC1, AC2, AC3, AC4
      点検: crossで確認する。別作業ツリーのコミットからreleaseを構築し、固定したペイン報告と実FD、同じIDで別内容のA/B、実フレームの復元とSHA-256、SSH切断と再選択の両方を観測する。
