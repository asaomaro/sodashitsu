# アーキテクチャ · 現行のペインの会話記録

## コンポーネントと依存

- `sodashitsu-protocol` が `agent_conversation` の入力、カーソル、ページ、本文と結果を定義する。セッションとrunの型は現行のものを使う。
- `crates/agent-usage/src/source` の `Sources` が元の記録を選ぶ。ClaudeとCodexの候補選択・FD検証を既存の利用状況と会話ページで共有する。会話固有の抽出、ページ境界、SHA-256の照合は元の記録を開いた後に行う。
- `crates/server/src/runtime/agent_usage.rs` の既存の読取り所有処理を両方から使えるようにする。接続・対象の検証は `agents::Context` と `BindingScope`、実FD、取消と期限の処理は `sodashitsu-persist`。時限と使用枠は共通とする。
- `runtime/ws` が通常ログインまたはBridgeのTerminalClientからの要求を結び付ける。Aでの返答の中継は、既存の `machines/proxy/websocket.rs` と `machines/scope.rs` を使う。会話のデータは実際のペインがいるBにだけ読ませる。

## 処理フロー

```mermaid
sequenceDiagram
    participant Browser as 認証済み画面
    participant Relay as SSH経路のA
    participant Peer as ペイン所有側のWS
    participant Hub as ペインHubと会話の報告
    participant Read as 読取り所有処理
    participant File as 検証済み記録FD
    alt ローカルのペイン
        Browser->>Peer: 通常ログインWSで要求
    else SSH先のペイン
        Browser->>Relay: Aの選択中のスコープで要求
        Relay->>Peer: Aで往路を照合しBのTerminalClientへ中継
    end
    Peer->>Hub: 接続で認証し現在の会話の証明を取得
    Peer->>Read: 接続ごとに1件を受け付ける
    Read->>File: 共通枠2件のうち1件を保有し有界で読む
    Note over Peer,Read: PeerはWS受信と切断を継続
    alt 現在の要求が継続
        File-->>Read: 窓のバイトと同一性の照合結果
        Read->>Read: FDを閉じ、抽出・ページ化とエンコードを完了
        Read-->>Peer: エンコード済みページ・元報告の証明
        Peer->>Hub: 送信受付前の現在性を照合
        alt ローカル
            Peer-->>Browser: 現在の通常ログインWSに返信
        else SSH
            Peer-->>Relay: 現在のBのTerminalClientへ返信
            Relay-->>Browser: Aで復路のスコープを照合して返信
        end
    else 切断または認可・期限の終了
        Peer->>Read: 接続終了時に受信側を解放
        Read->>File: 実処理に取消を通知
        File-->>Read: 操作完了とFDの回収
        Read->>Read: 共通枠を返却
    end
```

## インターフェースと寿命

| 境界 | 所有する情報と上限 |
| --- | --- |
| WS → 認証と対象 | 現行の最大1024バイトの要求。接続IDは受信したWSのleaseから取得。要求のpane・run・会話をその接続で検証する。 |
| 対象 → 読取り | ワークスペース版、現在のrun、同runに属する報告世代、認証済み接続と絶対期限。通常の書き込みと競合しても処理上限は4秒を維持する。 |
| Sources → ページ | 固定のルートから検出した検証済みFDとその長さ。1MiB窓、過大行のみ16MiBまで走査し、表示本文は100件、現行WSフレーム1MiBを越えない。 |
| ページ → WS | 読取り所有処理で組み立てたJSONと、同期受付に使う元の接続・run・会話報告の証明。ACK待ちの端末表示を妨げないよう、準備は接続ループから分ける。 |
| SSH A → B | Aの現在のscopeとBのTerminalClient。既存の双方向中継で失効を確認し、遷移したscopeへ返信を再配信しない。 |

## 設計判断

- 本文のページは既存WebSocketで読み取る。通常ログインとSSHで同じ読み取り処理とフレーム規則が使える。現在の会話の確認で新しい通信用接続や永続状態は作らない。
- 結果の準備を非同期の読取り所有処理に置く。接続の受信ループは結果を受けるイベントとWSの受信を進める。接続から結果受信側をドロップした場合は読取りを取り消し、所有処理がFDを返した後で共通枠を返す。ワークスペース変更、run終了、報告世代の変更、ログアウト、SSH失効、停止も同じ所有処理の終了につなげる。
- 現在性の短い検査はワークスペースの現在の版、接続とログインの公開ガード、実runと報告のゲートの順に行う。既存のロック順と交差を確認する。レコードの読取り、JSONの作成、非同期の送信待ちは先に済ませ、ガードは同期受付の間だけ保持する。停止または失効を先に受けた応答は既存の接続へ本文を送らない。

## タスクへの申し送り

1. リクエスト・ページ型と、固定版の例で本文・読取り位置・サイズを検証する。
2. 二種類の探索とFDを共有し、途中追記・同名候補・最大位置を実ファイルで検証する。
3. 実ペインの報告から接続の同期受付までを結線し、読み取り中の失効に対する本文拒否と枠の回復を確認する。
4. 実SSHと通常WSでエンドツーエンドを検証し、対象の利用状況を同じ配布版で回帰確認する。
