# 点検とレビュー

## 要件 R1

CHECK: findings
FINDINGS: 3
- [should] 同一会話ID再利用後の遅い終了の保証範囲を固定する。 — 根拠: requirements.md:9 [conv:-]
- [should] 各イベント後の読み取りの内容を固定する。 — 根拠: requirements.md:24 [conv:-]
- [should] 会話IDを読み取れる主体と範囲を固定する。 — 根拠: requirements.md:24 [conv:-]

異なる会話IDの遅い報告と、同一会話IDの受理順の限界を区別した。開始・再開・切替と終了の出力を定め、通常のローカルHTTPログインを参照資格とした。

## 要件 R2

CHECK: ok
FINDINGS: 0

会話IDの参照権限、各イベントの観測、および同一IDの保証範囲を再確認した。

## 設計 R1

CHECK: findings
FINDINGS: 2
- [should] 同じ会話IDに対する複数接続の確定順を明確にする。 — 根拠: design.md:15 [conv:-]
- [should] stdinから応答までの総期限を両方遅らせて検証する。 — 根拠: design.md:26 [conv:-]

Hubで認証・期限を照合して状態を確定する順に統一した。同一の呼出しのstdinとソケット応答を遅らせる条件を追加した。

## 設計 R2

CHECK: ok
FINDINGS: 0

確定順と単一の期限を検証する条件を再確認した。

## 構造設計 R1

CHECK: findings
FINDINGS: 3
- [should] エンジン終了状態の読取とPTY退役を区別する。 — 根拠: architecture.md:20 [conv:-]
- [should] HTTPの読み取りが共通行列を占有しない境界を定める。 — 根拠: architecture.md:21 [conv:-]
- [should] 標準入力の読み手がCLIの終了を遅らせない方式を明確にする。 — 根拠: architecture.md:25 [conv:-]

実行中の会話終了、次の開始、runの退役の遷移を明記した。HTTP読取の独立4枠と2秒、Hubでの終結までの枠の所有を設計にも追加した。stdin前からの期限と同期poll/readを固定した。

## 構造設計 R2

CHECK: ok
FINDINGS: 0

終了状態、HTTP読取の枠・期限、CLIの標準入力の終結条件を確認した。

## 作業計画 R1

CHECK: findings
FINDINGS: 2
- [should] 報告済みペインの削除と通常再起動の具体的な検証手順を足す。 — 根拠: tasks.md:16 [conv:-]
- [should] 両エンジンの入力列と対応する状態を固定する。 — 根拠: tasks.md:28 [conv:-]

削除はT2、同じ状態での通常再開はT4へ置いた。T4は両エンジンで開始・再開・切替・遅い終了・現在終了を観測する。

## 作業計画 R2

CHECK: ok
FINDINGS: 0

両エンジンのイベント列と削除・再起動の受け入れを再確認した。

## タスク点検ログ

### T1 R1

CHECK: findings
FINDINGS: 1
- [should] 同一エンジン・同一会話IDで再開した後の終了を独立に観測する。 — 根拠: crates/protocol/src/agent_report.rs:199 [conv:-]

同じエンジンと会話を再開し、sourceが変わって現在報告となった後、その会話の終了で終了済みになることを明示した。

### T1 R2

CHECK: ok
FINDINGS: 0

同一会話の再開、遅い別会話の終了、状態ごとの型と既存状態照会を確認した。

### T2 R1

CHECK: findings
FINDINGS: 3
- [should] Hubの入場でも通常のセッションかを確認する。 — 根拠: crates/server/src/runtime/panes/mod.rs:298 [conv:-]
- [should] 会話IDを保持している間に既存の担当観測を検査する。 — 根拠: crates/server/src/runtime/panes/tests/agent_reports.rs [conv:-]
- [should] 正常なHTTP読取がHubに入った後のログアウトでも開示されないことを検証する。 — 根拠: crates/server/src/runtime/panes/tests/agent_reports.rs [conv:-]

通常ログインの条件をHubの入場に追加し、認証済みの実ブリッジ資格での拒否を検証する。既存観測は報告済み状態で確認し、実HTTPの読取をHubで待たせて、その間にログアウトを完了させる試験を追加した。

### T2 R2

CHECK: ok
FINDINGS: 0

実ブリッジ資格の拒否、報告中の観測分離、照会入場後のログアウトと読取回収を再確認した。

### T3 R1

CHECK: findings
FINDINGS: 1
- [should] pollの後に別の読者がパイプを空にしてもreadを待たせない。 — 根拠: crates/sodactl/src/agent_hook.rs [conv:-]

フックのstdinパイプをLinuxの `/proc/self/fd` から別のファイル記述で非ブロッキングとして開く。元のstdinのフラグに触れず、競合時のEAGAINから同じ期限で待ち直す。実パイプで元のフラグ、別の読者による排出後のEAGAIN、EOFを確認する。

### T3 R2

CHECK: ok
FINDINGS: 0

別の読者がstdinのデータを先に取った場合も期限付きで終了できることと、元のstdinを変更しないことを確認した。

### cross R1

CHECK: ok
FINDINGS: 0

報告の型、認証、フックの期限と入出力、通常ログインとの境界、現行runの状態と実起動試験の対応を確認した。

## 最終独立レビュー R1

CHECK: ok
FINDINGS: 0

独立した担当は、報告と参照の厳密な型、カーネルと個別実行の認証、期限と状態の所有、HTTPとブリッジの境界を確認した。主担当は完了条件6件の実装と証拠を照合した。設定例と、実アカウントでの未検証条件は利用手順に記録した。
