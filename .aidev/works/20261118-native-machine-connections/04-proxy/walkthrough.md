# レビューガイド

## 接続元サーバーの責務

接続元Aでのログインから、設定変更と実接続 B の選択を受け付ける。変更は起動ID・一覧リビジョン・操作IDを持ち、結果を同じログインから照会できる。選択には同じ利用者、対象プロファイルの世代、物理接続、Bのインスタンスを照合してスコープを発行する。

```mermaid
sequenceDiagram
    actor C as クライアント
    participant A as 接続元A
    participant B as 接続先B
    C->>A: 現在のセッションで接続先を選択
    A->>B: 現在のSSH回線で接続先用の権限を取得
    A-->>C: スコープID
    C->>A: スコープ内のHTTPまたはsoda.v1
    A->>B: 専用チャネルで取得・端末操作
    B-->>A: 接続先が発行した結果
    A-->>C: 現在のスコープに結果を返す
```

- 設定変更と許可する転送先は `crates/server/src/runtime/http/machines.rs:10` と `crates/server/src/runtime/http/machines/relay.rs:199`。転送先は既存のBルーターと同じ許可表から選ぶ。
- 端末はBが発行した接続とrunを使う。取消時はmuxの未送信領域を閉じる。物理的な書き込みに進んだかどうかを結果分類に使う。所有している処理は実I/Oが終了するまで回収する。対象は `crates/server/src/runtime/machines/proxy.rs:172`、`crates/server/src/runtime/machines/proxy/websocket.rs:175`、`crates/server/src/runtime/bridge/mux/driver.rs:170`。
- 一覧と概要は通常のWebSocketで配信する。購読中だけ別の概要チャネルを開いて共有し、解除と期限の更新時に回収する。送信時に実接続をもう一度照合する。対象は `crates/server/src/runtime/machines/metadata.rs:302` と `crates/server/src/runtime/ws.rs:141`。
- CLIはAを経由し、一覧とスコープの接続先が一致した場合だけ端末を読む。応答が壊れた変更では元の操作IDを保持して状態照会に使う。対象は `crates/sodactl/src/machines.rs:400`。

独立作業ツリーの試験結果は[test-result.md](test-result.md)。接続先のVue表示と実ブラウザーからの操作は次の子工程と親の統合試験で確認する。
