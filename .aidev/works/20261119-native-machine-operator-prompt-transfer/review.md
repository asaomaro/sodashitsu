# 点検記録 — 追加指示の物理接続と引き渡し

## タスク点検ログ

### T1

CHECK: ok
FINDINGS: 0

専用要求の対象とrun、明示した空の応答、展開後の64 KiB、診断内容、元の拡張の引渡し状態を点検した。Rust108件、Node SDK14件、TypeScriptの型検査が通過した。

### T2

CHECK: ok
FINDINGS: 0

BのActor、引受、物理PJと確定済みrunを前後に照合する。本物の二つの取得を重ね、一件だけが先に本文を所有したこと、二回目の応答と元拡張の状態を確認した。タスク関連61件の対象試験が成功した。

### T3

CHECK: ok
FINDINGS: 0

通常ログインと現行Pinでだけ専用の取得を使う。開発ビルドの実OpenSSHで、最初の本文、二回目の空の結果、Bで確定してからAが応答を読まず物理回線を閉じる試験、再接続の拒否を点検した。

### cross

CHECK: ok
FINDINGS: 0

専用要求と相関、Bの権限と一度の本文移動、Aの現行ログインとPin、実SSHで応答を読まずに回線を閉じた後の拒否を点検した。

## Round 1

- [should] 最初の物理照合から本文の応答までにPJが置換された場合、旧PJの本文を返し得る。取り出した本文を返す前に元の対象と物理PJを再照合する。根拠は `runtime/tasks/operator/machine.rs:276`、同 `:337`。 [conv:-]
- [should] 専用取得の要求と応答が派生のDebugへAの内部run IDを出している。診断から伏せ、通信では相関に使い続ける。根拠は `tasks/src/machine_operator.rs:95`、同 `:335`。 [conv:-]
- [nit] 実SSHで応答を喪失した試験の記録を、要求側での未読と明記する。試験用クライアントの実SSHとAのRelay結合の観測を区別する。根拠は `test-result.md:24`。 [conv:-]
