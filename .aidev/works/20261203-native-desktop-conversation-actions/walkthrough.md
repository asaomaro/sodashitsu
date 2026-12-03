# レビューガイド: ネイティブ会話からの専用操作

## 変更概要 / 目的
Linux GTKの専用会話からClaude Code/Codexを明示開始し、現在の担当へ本文を送り、確認して停止・再開始できる。既存の固定run閲覧は同じ入口の全UUID指定で使える。

## 重要ポイント
端末UUIDは対象名であり秘密ではない。通常ログインと実loopback接続で認可し、サーバー起動世代・binding revision・run・固定actor・一回限りの票を照合する。受付後の処理は画面の切断とは独立して結果を所有し、GTKは元の操作を照会するだけで再送しない。

native ELFのroot imageをfork前後で証明し、専用actorを固定する。保存済みbindingや種別名だけで入力権限を作らない。actor未確認時は会話readerを回収して本文を取り下げる。元runが移動中なら変更を拒否し、完全回収後だけ新しいrunを開始する。

## 処理フロー
```mermaid
sequenceDiagram
    participant UI as GTK
    participant WS as 認証済み管理WS
    participant Owner as 保存・PTY所有者
    UI->>WS: 現在の対象と操作票を取得
    UI->>WS: 明示操作と観測した対象の組
    WS->>Owner: 受付記録と変更の所有を渡す
    Owner->>Owner: 現在性を再照合・実行・結果回収
    UI->>WS: 元の操作IDの結果を照会
    WS-->>UI: 確定・部分・不明を区別
    UI->>UI: 元の対象と編集版にだけ反映
```

## 主要な変更箇所
- `crates/server/src/runtime/desktop_conversation.rs:53`: 票/受付/結果の容量・寿命と再実行抑止。
- `crates/server/src/runtime/panes/desktop_conversation.rs:55`: 書込み時の保存対象・接続・run・actor・手入力世代の再照合。
- `crates/desktop-assistant/src/conversation/actions.rs:128`: 管理接続と読取りの回収、未知結果の照会。
- `crates/desktop-assistant/src/linux/conversation_window.rs:246`: GTKの明示操作、確認、草稿と表示。
- `crates/desktop-assistant/src/linux/conversation_window.rs:961`: 送信時に持っていたfocus intentだけを、対象再確認後に戻す。背景更新や利用者のfocus変更では奪わない。
- `scripts/smoke_desktop_conversation_actions.py:1`: 実GTK/WS/PTY、遅延・応答喪失・再起動・Partialを観測。

## リスク / 確認範囲
通常release三成果物と隔離Linux GTK/実PTYで確認。旧普通GTKが同じfocus assertionで失敗し、保存済みの同じ修正版で再成功した。直接native ELFのClaude/Codexを対象とし、script/Node wrapper、外部AIの応答内容、他OSは未受入。画像・音声添付と人格/モデル設定は別の残機能。初回移行readerは追加していない。
