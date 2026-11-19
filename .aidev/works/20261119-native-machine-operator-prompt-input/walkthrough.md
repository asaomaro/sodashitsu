# レビューガイド — 操作元Aの追加指示

Aで起動したClaude Codeの最初の会話に対し、接続先Bの拡張が登録した本文を受け渡す。Bは引渡し済みの指示IDに対する結果を保持する。Aは本文を私用ファイルに保存し、現在のPTYへ読み取りを求める短い案内を渡す。

```mermaid
sequenceDiagram
    participant B as Bの拡張と依頼台帳
    participant A as Aの起動担当
    participant H as Aのペイン所有者
    B->>B: 元アプリの本文を受け付ける
    H->>H: 実行の最初の会話で待機を観測
    A->>H: 会話と待機世代を照合
    A->>B: TakePrompt
    B-->>A: 指示IDと本文を一度返す
    A->>A: 私用ファイルに保存
    A->>B: CheckPrompt
    A->>H: 現行の会話と待機で案内を受け付ける
    H->>H: ファイルの再照合後に追跡付きPTY入力
    H-->>A: 書込み量または失敗
    A->>B: FinishPrompt を一度試行
```

- Bの `crates/server/src/runtime/tasks/operator/machine.rs` は現在のActor・引受値・runと指示IDに加え、元の物理PJを確かめる。
- Aの `crates/server/src/runtime/operator_requests/machine/followup.rs` はBへの一回の引渡しと結果、同じ通常ログイン、同じ物理接続、ファイルの回収を所有する。
- Aの `crates/server/src/runtime/panes/prompt_input.rs` と `owner.rs` は最初の会話と待機世代を確認する。物理照合中も通常入力を処理し、会話変更や通常入力を先に受け付けた場合は保留を取り消す。追跡PTY writerも実書込み試行ごとに同じ失効と権限を確認する。
- 結合試験は実OpenSSH、実PTYおよび両SDKを使う。模擬Claudeが実CLIから正規の待機報告を行う。入力成功はPTYの全バイト受領を指し、エージェントによる本文の読み取りや仕事の完了はペインで確認する。
