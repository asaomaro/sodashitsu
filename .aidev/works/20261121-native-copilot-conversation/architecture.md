# 構造 · GitHub Copilot CLIの現在の会話

## アーキテクチャ概要

始動を報告するプロセス、報告を所有するペインrun、本文を読むサーバー、応答する接続を個別に固定する。接続先Bを選んだとき、会話の資格と記録の実体はBで確認する。Aに同じUUIDがあってもBの読み取り先は変わらない。

## コンポーネント

| コンポーネント | 責務 |
| --- | --- |
| `sodactl::agent_hook` | 固定イベントからCopilotのUUIDを抽出し、現在のペインソケットで送る |
| `protocol::agent_report` とサーバーペイン所有者 | 既存のrun資格で開始報告を受理し、現在会話と報告世代を扱う |
| `protocol::agent_conversation` と `agent_usage::Broker` | 要求のengine・会話を報告と照合し、既存の容量・期限で実行先の読取りを起こす |
| `agent_usage::source` | サーバーが決めたルート、UUIDディレクトリー、ファイル、先頭イベントを固定する |
| `agent_usage::conversation` | Copilotイベントから本文を抽出し、既存のページを生成する |
| `runtime/ws/conversation.rs::deliver` | 公開時にログイン、現在run・報告、接続を再確認する |

## インターフェースとデータモデル

現在の報告と会話WSは `ReportedEngine` で既存の `Engine` またはCopilotを表す。Copilotの開始は検証済みUUIDの `CopilotSessionId` を持つイベントとし、wireとフックで同じ検証を使う。担当入力、既存の履歴再開・転送・SDKは `Engine` を使う。両方を使う箇所では、報告の `ReportedEngine` が所定の `Engine` を表す場合だけ操作を続ける。

`Cursor` と `Page` は現行の構造と上限を使い、 `Page` のkindに `copilot` を追加する。記録はファイルを開いた同じ操作内で先頭行と利用可能な行を読み、次回の位置としてoffsetとrevisionを返す。

## 処理フロー

```mermaid
sequenceDiagram
    participant C as 通常ログインの要求元
    participant M as AのSSH中継
    participant W as 記録を持つサーバーのWS
    participant P as 実行先ペイン
    participant R as 実行先のrun所有者
    participant F as 実行先の有界な記録読取り
    P->>R: 現在のrun資格でCopilot開始UUIDを報告
    alt ローカル
        C->>W: ログイン済みWSで要求
    else 機器選択
        C->>M: Bを選択したscopeで要求
        M->>W: 同じ物理接続のBのTerminalClientへ中継
    end
    W->>R: workspaceとpaneとrunの現在報告を照合
    R-->>W: 現在報告の照合情報
    W->>F: 確認済みUUID、ページ位置、期限
    F->>F: 正確なパス、先頭のUUID、FD、ページ位置、記録名を検証
    F-->>W: 検証済みページ
    W->>R: runと報告世代を公開直前に照合
    W->>W: ログインのConnectionGrantと機器actorの有効性を確認
    alt ローカルの有効なWS
        W-->>C: ページ
    else 機器の有効なWS
        W-->>M: 元のB接続とscopeでページ
        M-->>C: 同じ要求元へページ
    else 報告だけが変わり接続が有効
        alt ローカル
            W-->>C: agent_changed
        else 機器選択
            W-->>M: agent_changed
            M-->>C: agent_changed
        end
    else 物理接続またはscopeを失効
        M-->>C: 旧scopeの接続終了。本文は送らない
    end
```

## 設計判断

既存の報告の所有者とセッション境界でCopilotを読む。Copilotのための別のポート、任意パス、別ページ規約は導入しない。狭い入力・転送の型を保つことで、会話種類の拡張をそのまま操作権限へ広げる変更を防ぐ。どのページでも先頭行を先に確認するため、古い位置から読み始める場合にも別の会話の本文を送らない。

## タスクへの申し送り

最初に報告と会話型・他操作の境界を変更する。次に実行先の記録の場所、読取り、本文抽出を実装する。その後、実PTY・通常ログイン・実SSHで同じUUIDのA/B分離を確認する。配布CLIを隔離PTYで使う試験は `scripts/smoke_agent_conversation.py` の `report`、通常と実SSHで読む試験は同ファイルの `main` と `open_scope` に倣う。応答のエンコード後、WSの送信前に `Broker::before_publication` で報告を更新する。記録差し替えは `Sources::after_conversation_open_for_test` で検証対象のFDが固定された後に行う。
