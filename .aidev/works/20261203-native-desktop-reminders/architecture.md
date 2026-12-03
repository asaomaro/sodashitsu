# 構造設計: Linuxデスクトップの端末別リマインダー

## コンポーネントと所有者

```mermaid
flowchart LR
    GTK["GTK3 主スレッド"] -->|"現在の画面操作"| Worker["デスクトップの接続ワーカー"]
    Identity["設定先に保存する端末UUID"] --> Worker
    Worker -->|"認証済み HTTP / 共有JSON型"| HTTP["runtime/http/reminders.rs"]
    HTTP -->|"CallerGrant / 単一の変更キュー"| Owner["runtime/reminders の単一所有者"]
    Owner -->|"原子的置換 / 保存結果"| Files["StateFiles → persist"]
    Owner -->|"確定スナップショット"| HTTP
    Worker -->|"現在世代の新着と取消"| Voice["音声の所有者 / 再生1・保留1"]
    Voice -->|"固定の引数形式・SIGTERM / wait"| CLI["隣の soda voice speak"]
    CLI --> Children["既存 Python CORE・ALSAの子"]
```

| 場所 | 責務と依存 |
| --- | --- |
| `crates/server/src/runtime/http/reminders.rs` と `http.rs` | ルートとnamespace admission。既存のOrigin・通常session・`CallerGrant` で要求を確認し、上限と固定のエラーコードを適用して所有者に渡す。読取りは端末で絞った確定スナップショットを返す。 |
| `runtime/reminders.rs` と必要な下位モジュール | 専用Brokerと単一Owner。端末・対象・操作資格、期限、容量、変更の直列化と状態遷移を所有する。完了通知を受け取るHTTP側が離れても、開始した変更は保存結果まで所有する。 |
| `runtime/storage.rs` の `StateFiles` | リマインダー文書専用のload/saveを追加する。既存のファイル検査、writer、OperationPool、原子的置換と保存効果を再利用する。保存幅やschema検査はリマインダーのDTOが担う。 |
| `runtime/mod.rs` と `runtime/transport.rs` | 既存ランタイムの初期化で専用Broker/Ownerを用意し、`Shared` と終了joinへつなぐ。停止時は新規受付を閉じ、開始済み保存を回収してからjoinを完了する。 |
| `crates/management-client` と `crates/desktop-assistant` | 管理クライアントが数値loopback・cookie・期限・有界HTTPを扱う。GTKがフォームと焦点を担当し、専用ワーカーが接続世代、一覧、変更結果と音声の起動・停止を管理する。既存のローカル設定先に端末IDを保存する。 |

境界の根拠は既存の認証、保存所有、GTK3ワーカーと音声CLI。 [調査 F7〜F13・A1〜A5](research.md#判明した事実)

## 共有の通信型と内部の保存型

現行の共有JSON型は `crates/protocol/src/desktop_reminders.rs` に置き、`json` featureで公開する。サーバーとデスクトップは同じ型を利用する。APIは [設計のHTTP仕様](design.md#http) に従う。

| 共有型 | JSONフィールド |
| --- | --- |
| `CreateReservation` | `id, due_at_ms, title, body` |
| `Reservation` | `id, due_at_ms, title, body, delivered` |
| `Arrival` | `id, due_at_ms, title, body, arrived_at_ms, arrival_revision` |
| `Snapshot` | `revision, reservations: Reservation[], inbox: Arrival[]` |
| `Receipt` | `id, revision` |

IDは正規表記の非nil UUIDで、時刻とrevisionは非負の整数。サーバー内の保存DTOだけがschemaと端末IDを持つ。Ownerが確定済み文書から対象端末を抽出して共有型へ写す。到着と予約は同じIDを使い、期限処理で `delivered` の更新と `arrival_revision` を含む未確認の挿入を同時に保存する。

## 障害と終了の境界

- 文書が存在しない初回だけ空で開始する。不正・未知版の専用文書は保存したまま、リマインダーのBrokerを利用不能として返す。既存の一般予約型とその起動・終了経路は専用文書の読取りに依存させない。
- HTTPへの成功応答と一覧の更新は保存結果の確定後。専用文書の変更結果が不明なら新しい変更と期限処理を止め、旧スナップショットを公開しない。専用文書だけの障害はこの経路で扱い、一般予約用 `save_schedules` の `clients.fault()` をコピーしない。共通ランタイム自体に障害がある場合は既存の終了処理に従う。
- GTKの接続先と端末IDの組は窓を開くときに確定する。接続先設定は次回起動で解決する。閉鎖や失効でワーカーが世代を失効させ、古いHTTP結果、音声の保留、動作中のCLIを回収する。音声の所有者は停止後のwaitまで担当し、その間は後続を開始しない。

## tasks への申し送り

同じworkの三タスクを順に進める。状態、権限、プロセス回収は独立点検で確認する。

1. **T1 サーバーと共有wire**。通信型、HTTP、専用状態とOwner、永続化、ランタイム結線。期限・削除・確認の競合、認証と保存結果を含む。
2. **T2 GTK・接続・端末識別**。T1のHTTPを利用し、端末ID・ローカル日時・一覧・フォーム・明示変更・結果不明の読み直しを実装する。
3. **T3 音声と利用経路の確認**。T2の現在世代の新着を既存CLIへ結線し、再生・停止・回収を実装する。隔離サーバー、実GTK、ALSAで全経路を確認し、利用手順を整える。
