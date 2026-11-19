# レビュー記録 — ペイン内プログラムの質問

requirementsを2回独立点検した。製品の画面登録、再接続と同一サーバーの範囲を一次資料で確認してから調整し、R2は指摘0件。design R1で既存の境界の出所を記載する指摘が1件あり、調査と実装への参照を示してR2は指摘0件。architectureとtasksは指摘0件。

### T1 R1

CHECK: findings
FINDINGS: 1
- [should] 直接デシリアライズした回答は、本文の8KiB上限を回答と結果の型経由で迂回できる。 — 根拠: `crates/protocol/src/pane_question.rs` [conv:-]

型を受け取る回答検査と結果のエンコード・デコードに同じ上限を掛け、直接変換した12問分の回答も拒否する試験を追加した。

### T1 R2

CHECK: ok
FINDINGS: 0

検証済みの定義だけを公開し、直接組み立てた回答にも定義とサイズの検査を掛ける型境界を確認した。

### T2 R1

CHECK: ok
FINDINGS: 0

現在のrunから発信元の資格を発行し、現在の画面、一回の回答、切断・停止・期限と通知を同じ台帳で管理することを確認した。

### T3 R1

CHECK: ok
FINDINGS: 0

既存の短い受付、質問用の枠、UIDとrunの認証、2行目の境界、停止と回収、CLIの入力と結果の扱いを確認した。

### T4 R1

CHECK: ok
FINDINGS: 0

通常WebSocketの登録と再登録、一覧と本文の境界、送信直前の資格、厳密な入力と実画面間の競合、実ブリッジの拒否を確認した。

### T5 R1

CHECK: ok
FINDINGS: 0

実sodaとsodactlのCLIを使う恒久入口、通常WebSocketの登録・回答、失敗時の出力、使い方の条件を確認した。
