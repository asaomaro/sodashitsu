# 構造 · GitHub Copilot CLIのペイン別利用状況

## 概要

通常HTTPと選択機器のWSから、現在のペイン報告と実行先のサーバーが所有する記録を結ぶ。開始UUIDの読取りと改行境界は現在会話の実装と共有する。利用状況の数値は実行先サーバーが保持し、操作元は現在scopeの返信を運ぶ。

## コンポーネント

| 場所 | 責務 |
| --- | --- |
| `agent-usage::source::copilot` | 実行先の根、UUID、固定ファイルと先頭イベントを確定する |
| `agent-usage` の増分集計 | 完結行の位置と同じ物理実体の統計を保持し、4MiBの追加読取りから有限の数値を返す |
| `protocol::agent_usage` | 数字、モデル・時刻、AIC、プレミアム、進行状態を公開する |
| `runtime::agent_usage::Broker` | 現在runと報告を照合し、2つの物理読取り枠と期限を管理する |
| 通常HTTPと選択機器WS | 認証、現在の機器scopeを確かめ、元の要求の結果を返す |

## データと公開の境界

一つの増分状態はセッションUUID、ファイルのdevice/inodeと直前のサイズ・mtime・ctime、完結行または大行廃棄中のoffset、検証印、数字、有限のモデル名、時刻、進行モード。固定された実行先の `Sources` が最大64件の状態を保つ。各要求で同じ名前の私有FDと最初のUUIDを確認し、実体・サイズの変化と、位置の先頭および直前の検証印を照合する。 Copilotが既存行を変更せず追記する前提で、長くなった同一inodeの既読部分は先頭・読取り位置直前の各4KiBを検証する。両方を保ったまま中間だけを手作業で書き換えて伸ばす場合は検出範囲外。途中の候補集計はローカルのコピーで作り、同じファイルが現在名にあり操作が期限内で生きていることを確認して一度だけ採用する。途中で取消や物理エラーが来たらコピーを破棄する。

同じUUIDの集計が進行中なら二重に開始せず `capacity` を返す。使用中のエントリーを保持し、空きがなければ使用されていない最も古いものを回収して登録する。処理中のエントリーも64件に含め、物理作業は既存ブローカーの2枠まで。ファイルFD、原文、作業フォルダー名をキャッシュに残さない。

公開時には通常の `BindingScope` のrun・報告世代を使う。機器WSは実行先の `BindingScope::publish_report` に、元の接続と物理ブリッジactorを渡して返信の確定を照合する。操作元Aが選択した接続のscopeと元のWSが返信を受ける。汎用機器HTTPの利用状況は現行の拒否を維持する。

## シーケンス

```mermaid
sequenceDiagram
    participant C as 利用者
    participant A as 操作元の機器中継
    participant E as 記録を持つ実行先の入口
    participant B as 実行先の利用状況ブローカー
    participant F as 実行先のSources
    alt ローカル
        C->>E: 通常ログインのHTTPまたは現在WSで現在実行を指定
    else 選択機器
        C->>A: 選択済みのscopeのWSで現在実行を指定
        A->>E: 現在のTerminalClient接続を通す
    end
    E->>B: 認証済みの現在runの読取り
    B->>B: 現在の報告UUID・種類を確定し物理枠を取得
    B->>F: 実行先の現在報告と期限
    F->>F: ファイルと位置を固定し数値を有界に集計
    F-->>B: 公開できる数値と進行状態
    B-->>E: 同じ報告の返信
    E->>E: WSでは現在run・報告と元接続を送信直前に照合
    alt runも報告も接続も有効
        alt 選択機器
            E-->>A: 元のBの物理接続で返信
            A-->>C: 元scopeも有効なら返信
        else ローカル
            E-->>C: 通常応答
        end
    else 接続は有効でrun・報告が変化
        alt 選択機器
            E-->>A: agent_changed、数値無し
            A-->>C: 同じscopeにエラーを返す
        else ローカル
            E-->>C: agent_changed、数値無し
        end
    else 物理接続またはscopeを失効
        A-->>C: 元のWSに数値を返さず終了
    end
```

## 設計判断

現在会話のファイル選択を再利用し、利用状況のI/Oも既存のブローカーの上限に入れる。専用の定期ポーリングやビュー・アカウントの経路は作らない。未完結行を次の窓で読み直す場合は完結済みの数値を保ち、同じ行を二重に加算しない。別inode、短縮、同サイズの書き直し、検証印の変化やキャッシュ回収では先頭から集計し直す。

## タスクへの申し送り

数値の型と固定イベントの変換を先に作り、同じファイルの追加読取りと状態の有限性を確認する。次に通常HTTPと選択機器WSを同じ数値処理へ結ぶ。外部worktreeの検証はAとBに異なる数値を保存し、I/O中に報告を変える試験は `crates/server/src/runtime/agent_usage.rs::Broker::read_fixture`、返信直前にrunを変える試験は同 `publication_fixture` を使う。どちらも `agent_changed` と数値無しを確認する。実OpenSSH切断は `scripts/smoke_agent_copilot_conversation.py` の `hold_result` と旧WS検査に倣い、旧接続の数値無しと新scopeの現在値を比較する。
