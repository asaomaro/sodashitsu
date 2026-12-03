# レビューガイド: 端末別リマインダー

## 変更概要 / 目的

Linuxのネイティブ画面で一回予約を作り、到着本文を保持し、明示的に確認済みにできる。音声はローカルprofileと明示有効化を選んだ場合だけ、既存Python/CORE/ALSAを利用する。通常のschedule・Web/TUI契約を広げず、現在形式だけを扱う。

## 重要ポイント

- インストールUUIDは名前空間であり秘密ではない。権限は通常loginのCallerGrant。専用ownerが期限・削除・ACKを直列化し、保存確定後だけ公開する。HTTP側が離れても受理した保存を所有する。
- 保存の8MiBと、全pendingの将来の到着を保存と同じJSONエンコードで予算化する規則を揃えた。既存の未確認を追い出さず、作成時に容量超過を拒否する。
- GTKの結果通知は操作ごと。receipt以上の再取得を待ち、応答喪失を自動再送しない。結果不明の対象有無は成否と区別し、当該操作と現在の観測に対する明示解除だけを許可する。
- 音声のproducerは最新状態・取消epoch・最新一件と件数を共有状態に反映する。CLIの回収中にイベントを無制限に積まず、回収後の状態を見直してから次を起動する。無処理時はCondvarで待つ。終了signalのhandlerも回収後まで残す。

## 処理フロー

```mermaid
flowchart LR
  UI[GTKの明示操作] --> HTTP[認証済みの有界HTTP]
  HTTP --> Owner[期限と変更の単一所有者]
  Owner --> Save[専用の原子的保存]
  Save --> View[確定snapshotとreceipt]
  View --> UI
  View --> Fresh[現在接続の新着だけを判定]
  Fresh --> Voice[再生一つと保留一つ]
  Voice --> CLI[隣のsoda voice speak]
  CLI --> Py[既存Python COREとALSA]
```

## 主要な変更箇所

- `crates/server/src/runtime/reminders.rs` — 文書の整合、エンコード予算、期限の一括確定、単一ownerと回復境界。
- `crates/server/src/runtime/http/reminders.rs`・`crates/protocol/src/desktop_reminders.rs` — 現行の厳格な共有型、namespace/対象/認証、固定の結果コード。
- `crates/desktop-assistant/src/preferences.rs` — ロックと排他的保存によるインストールUUID、壊れた既存IDを上書きしない読込み。
- `crates/desktop-assistant/src/reminders.rs` — 操作結果と再取得のbarrier、結果不明の現在値と解除、音声の接続baseline。
- `crates/desktop-assistant/src/linux/reminders_window.rs` — フォーム、本文、明示変更、切断/失効、キーと焦点、音声制御。
- `crates/desktop-assistant/src/reminder_voice.rs` — strict local profile、資格情報を渡さないCLI起動、有界状態と停止/回収。

## 確認範囲と制限

[正式なtest結果](test-result.md)の12AC表と[evidence](evidence/formal-smoke-r1.json)を入口にする。79の関連Rustケース、実GTK・実CORE/PCMと、明確に区別した停止用fixture、コミット済み外部worktreeの固定通常pairを検証した。Linux以外の画面と、物理FSに結果不明を誘発する試験は対象に含めていない。Node版の初回引継ぎ・旧形式reader・互換処理は追加していない。
