# レビューガイド: Linux process起動所有

## 変更概要 / 目的
Tokioのpost-spawn pipe登録が失敗しても、生成した拡張プロセスを直ちに所有し停止・回収する。公開APIと既存I/Oの契約は維持。

## 重要ポイント
`crates/extension-host/src/process/linux.rs:87`のOwnedChildはstd childと事前SIGCHLD購読を所有する。Heldでは最後のgroup signalまでWNOWAITでPIDを保持し、Disarmed後に回収する。Lostでは再wait/killしない。

## 処理フロー
```mermaid
flowchart LR
  Signal[SIGCHLD事前購読] --> Spawn[std spawn]
  Spawn --> Guard[即時OwnedChild]
  Guard --> Register[3 pipe登録]
  Register -->|成功| IO[既存I/O supervisor]
  Register -->|失敗| Drop[最終KILLとFD解放]
  Drop --> Reap[非blocking回収専用task]
```

## 主要な変更箇所
`crates/extension-host/src/process/linux.rs:176`のprivate登録境界に実子で失敗を注入。修正前のGuard配置へ戻す負対照は自己fixtureを安全cleanupした後に漏れassertionが失敗し、exact復旧後に成功。

## リスク / 確認したい点
runtimeを閉じる前にCompletionを待つ。通常groupの停止でありsetsid逃避子のsandbox保証はない。200ms drain切れと3秒全体timeoutを混同しない。他OS/実サービス結線は親の未完了範囲。
