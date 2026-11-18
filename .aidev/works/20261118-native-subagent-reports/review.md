# 独立点検とレビュー

## 要件 R1

CHECK: findings
FINDINGS: 3
- [should] 未報告から報告済みへの明確な状態遷移が必要。 — 根拠: requirements.md:25 [conv:-]
- [should] 表示・記録上限に達したときの件数と終了の扱いを固定する。 — 根拠: requirements.md:25 [conv:-]
- [should] 同じ親会話への再開と遅い停止の扱いを定める。 — 根拠: requirements.md:24 [conv:-]

最初の有効な開始を記録するまで未報告とし、保持したIDがすべて終了したときは報告済み0件とした。表示省略と記録上限後の全体件数不明を分ける。同一runの継続中の同じ親では保持し、終了からの再開や別会話への切替では初期化する。

## 要件 R2

CHECK: ok
FINDINGS: 0

未報告と0件、件数を確定できない状態、現在の親会話の再開と切替を再確認した。

## 設計 R1

CHECK: findings
FINDINGS: 2
- [must] 許可した最大文字列をJSONでエスケープすると応答16KiBを超える。 — 根拠: design.md:16 [conv:-]
- [should] 記録枠の再利用と件数が不完全な印の状態を検証で分ける。 — 根拠: design.md:20 [conv:-]

64件の最大長を保持して24KiBとし、実符号化上限と最大入力の試験を追加した。枠の再利用と同じ会話中のcount_incomplete維持を別々に観測する。

## 設計 R2

CHECK: ok
FINDINGS: 0

最大符号化サイズと記録枠の再利用後の件数表示を確認した。

## 構造設計 R1

CHECK: findings
FINDINGS: 2
- [should] 同じ親の継続と終了後の再開、同じIDの遅いイベントの扱いを分ける。 — 根拠: architecture.md:14 [conv:-]
- [should] 保持・表示の上限と件数の意味を明記する。 — 根拠: architecture.md:21 [conv:-]

継続の条件と再開後に区別できない旧イベントを明記した。保持と表示の別上限、満杯時の更新、件数と欠落の印を具体化した。

## 構造設計 R2

CHECK: ok
FINDINGS: 0

継続の確定順、保持と複写の上限、各フラグの意味を確認した。

## 作業計画 R1

CHECK: findings
FINDINGS: 2
- [should] 接続を維持した期限超過の検証を追加する。 — 根拠: tasks.md:16 [conv:-]
- [should] サイズ上限内の正規な子イベントに対するCodex指定の拒否も確認する。 — 根拠: tasks.md:22 [conv:-]

接続を保った期限超過と、上限内の有効な形を使う未対応エンジンの検証を追加した。

## 作業計画 R2

CHECK: ok
FINDINGS: 0

期限超過と未対応エンジンの観測を再確認した。

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

Claude限定の厳密な報告、親会話の現在性、上限と再利用、既存の報告と確認動作を照合した。

### T2 R1

CHECK: findings
FINDINGS: 2
- [should] 期限切れを受信側の切断から独立して確認する。 — 根拠: agent_reports.rs の待ち行列テスト [conv:-]
- [should] 子報告中に子一覧、既存の親報告、担当観測の応答形を確認する。 — 根拠: subagent_reports.rs の実接続テスト [conv:-]

受信側を維持した期限切れジョブを実際のHubへ投入するテストと、子が稼働中の3投影の照合を追加した。

### T2 R2

CHECK: ok
FINDINGS: 0

期限切れ・受信側存続時の回収と、現在進行中の子を含む3投影の分離を再確認した。

### T3 R1

CHECK: findings
FINDINGS: 1
- [should] UTF-8を保った実際のサイズで、上限の1バイト超過を検証する。 — 根拠: crates/sodactl/tests/agent_hook.rs [conv:-]

文字数に代えてバイト数で入力を構成した。

### T3 R2

CHECK: findings
FINDINGS: 1
- [must] バイト列を渡すテストコードをコンパイル可能にする。 — 根拠: crates/sodactl/tests/agent_hook.rs [conv:-]

ベクタを借用する4か所をすべて修正した。コンパイルと試験の通過後、独立点検担当が修正行を確認して残件なしとした。

### T4 R1

CHECK: ok
FINDINGS: 0

利用手順、恒久スモークの各モード、実ペインとブリッジの否定ケースを確認した。

### cross R1

CHECK: ok
FINDINGS: 0

公式入力から一行の報告、現在runと親会話への適用、参照の権限・期限、実PTYと実ブリッジまで、複数の層にまたがる条件を点検した。

## 最終独立レビュー R1

CHECK: findings
FINDINGS: 1
- [should] 明示停止後に記録が参照不能となっても、後の状態操作まで最大256件が保持される。停止の受理時に解放し、その時点の保持状態を検証する。 — 根拠: crates/server/src/runtime/panes/stop_jobs.rs:36 [conv:regression-negative-control]

Claude Codeのcommandとargsを併記する設定例は公式仕様と照合した。受け入れ基準の対応、配布用のRust727件・実起動2本、負対照5件の復元情報には追加指摘なし。

### T5 R1

CHECK: ok
FINDINGS: 0

T5の独立タスク点検で、通常認証・接続権限とrunが合った明示停止でのみ報告を解放し、既存の停止完了の待ち方が保たれることを確認した。実PTYから報告し、停止後の状態更新を促す前に実Hubの保持値を確認した。

### cross R2

CHECK: ok
FINDINGS: 0

明示停止による受付停止と実メモリーの回収を照合した。従来のターゲット照合、旧runの拒否、復旧時の初期化の境界を確認した。

## 最終独立レビュー R2

CHECK: ok
FINDINGS: 0

明示停止を受理して参照を閉じるのと同じHub処理で報告が解放されることを確認した。修正前の負対照、生きたPTYでの修正後の検査と、配布用ビルドの728試験・実起動2本を照合した。
