# 構造設計 — 作業状態と連動するネイティブ立ち絵

## アーキテクチャ概要

```mermaid
flowchart LR
    CLI["portrait 入口と同梱素材"] --> GTK["live GTK 窓"]
    CLI --> Worker["既存 Worker とインストール UUID"]
    Worker --> Status["専用 GET 監視"]
    Status --> WS["共有 WS の接続・フレーム処理"]
    WS --> Server["既存 desktop_conversation_get"]
    Status -->|"最新1件の watch"| GTK
    GTK -->|"明示起動・生存子1個"| Chat["独立した専用会話 GTK 窓"]
```

## コンポーネントとモジュール

Rust のパスは `crates/desktop-assistant/src/` 基準。通信期限、描画、操作の詳細は [design.md](design.md)。

| 実装箇所 | 責務と所有 |
|---|---|
| `conversation.rs:2` と新規 `conversation/status.rs` | GTK に依存しない GET 専用の監視。固定した URL・セッション・インストール UUID を受け取り、接続世代、単一 WS、直列ポーリング、再接続、最新値の watch を所有する。 |
| `conversation/actions.rs:197,204,241,255` | 既存 `Socket` を sibling 用に最小限公開する。公開面は `pub(super)` の生成、welcome、専用 GET、idle 受信と、対応する内部エラー型。汎用 `call` と mutation 操作は actions の内部に留める。 |
| `main.rs:31,33,39,88,141`、`linux/portrait_window.rs:16,48,76,91` | 既存 help、接続先と認証、Worker、同梱素材の crop/scale を共用する。入口は静的と live を分岐し、静的は素材と窓だけを開く。 |
| 新規 `linux/live_portrait_window.rs` | GTK MainContext 上で状態ラベル、描画、移動、全ハンドラー、子の起動・終了通知を所有する。`preferences.rs:118` の UUID 取得は有効なセッションがある場合に worker で一度実行する。 |
| `scripts/smoke_desktop_portrait.py:61,93`、`scripts/smoke_desktop_conversation_actions.py:160,425`、`docs/desktop-assistant.md` | 実 GTK の画素観測と隔離画面、実管理 WS・PTY・遅延応答の既存 fixture を起点にし、CLI と操作を文書化する。 |

## インターフェースとデータモデル

- `status::follow` は `Loopback`、セッション、device UUID、watch 送信側、oneshot stop を受け取る。通知は接続世代付きの表示状態とし、正常な観測のときだけ専用 `State` および確認結果を保持する。観測対象の比較には `(boot_id, binding_revision, run_id, agent_id)` を使う。切断、再接続開始、認証拒否、観測エラー時は確認結果を外す。bootstrap や worker 起動に失敗したときは GTK の起動元で診断に写し、会話ボタンを無効にする。
- `Socket` 内では、要求 ID を照合した返信を成功 payload、妥当なエラーコード、不正なエラー構造に分ける。既存 `Socket::call` はそれを従来の `Fault` に写し、未認識コード・不正な error 構造の `Unknown` など、既存の分類と呼出周期を維持する。live 専用 GET は妥当な `run_changed` などを観測エラー、不正な構造をプロトコル失敗として扱う。専用 GET の結果には操作 ticket を含めず、GTK へは `Current` 全体を渡さない。
- GTK の窓ごとの所有データは閉鎖状態、移動モード（元座標・仮位置）、手動抑制、描画 tick ID、画面・モニター・GTK 設定の signal ID、work area 確認用の GLib SourceId（最大一つ）と直近のモニター・矩形、watcher の MainContext タスク、会話子 slot を持つ。会話子 slot は子の参照と wait 用 Cancellable を一組まで持ち、終了 callback は窓への弱参照だけを持つ。公開プロトコルと設定 schema は変えない。

## 処理フローと終端

1. 入口が URL と認証入力を確定し GTK を開く。認証入力が有効なら Worker が既存 Store の device UUID を取得し、監視ループへ渡す。停止が先に来た場合は、開始済みの UUID 取得を既存の保存所有規約で収束させ、ソケットを開かず join する。
2. 監視は一つの socket owner で welcome → GET → idle 受信と次回期限の待機を繰り返す。応答処理と idle は同時に socket を読まない。Ping は同じ owner が上限内で処理し、stop・receiver 消失で抜ける。切断した socket と処理を破棄し、対象なしの更新を通知した後に次の接続世代を始める。
3. GTK watcher が最新値を読み、状態ラベルと tick の要否を変更する。画面の信号で work area を取り直し、選択モニター変更時に前のモニターの signal を解除して接続し直す。map 時に窓への弱参照を持つ1秒間隔の GLib タイマーを一つ登録し、モニターと矩形の初回取得時、および前回値からの変化時に既存の配置補正を呼ぶ。移動中の仮位置は明示操作と work area 補正で更新する。tick は可視性・動き設定・観測状態によって作成と明示解除を行う。
4. 「会話を開く」の活性化で最新 watch と子 slot を確認し、同一実行ファイルの専用会話を GIO で spawn する。wait 完了は生存中の窓だけに反映する。通常ログインの環境を引き継ぎ、確定 URL を argv で渡す。専用会話は同じ構成ディレクトリから現在の担当を読む。
5. unmap と destroy では work area 確認用の GLib source を明示解除し、直近のモニター・矩形を破棄する。destroy は閉鎖状態を先に確定し、tick を外し、画面・モニター・設定の signal を解除し、watcher を abort、子 wait を取消して slot を解放する。それから GTK main を終え、Worker の stop と join を実行する。取消後の wait callback が起きても破棄済みの窓を更新できない。独立会話と専用担当は継続する。

## 設計判断

- 共有範囲を既存 `Socket` と返信の構造検証に絞ることで、WS の上限や ID 検証を再利用できる。専用会話 coordinator は transcript、mutation、receipt の責務を持つため、立ち絵の監視は独立させる。
- 位置、描画、会話起動の所有者は GTK main の窓一つ。接続を処理する Worker に渡す識別子を起動時に確定することで、poll の再試行から窓の操作やフォーカスが変わる経路を作らずに済む。
- 子の終了待ちには GSubprocess の既存回収を利用する。窓が持つのは待機の callback と生存子数の上限であり、利用者が開いた会話の終了制御は会話窓に属する。

## tasks への申し送り

1. T1 — 共有 WS の境界と専用 GET 監視。既存会話の返信分類・周期を保存し、認証・遅延・取消・本文操作0件を局所検証する。
2. T2 — live GTK の入口、状態描画、移動、子の起動と閉鎖。既存静的入口と素材を使い、状態・操作・所有の境界を局所検証する。
3. T3 — 実 WM・コンポジタ・GTK・WS・PTY で [design.md](design.md) の全 AC を結合検証し、`docs/desktop-assistant.md` に利用手順をまとめる。
