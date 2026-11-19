
## タスク点検ログ

### T1

CHECK: ok
FINDINGS: 0

現在のUUID、厳密JSON、UTF-8本文、UTC時刻と繰り返しの境界を確認した。Rust5件が成功。

### T2

CHECK: ok
FINDINGS: 0

予定の作成・変更・削除、手動と自動、実行前スナップショット、完了の相関、一件性、4件枠と履歴上限を確認した。Rust11件が成功。

### T3

CHECK: ok
FINDINGS: 0

厳密な現行文書、実行IDと状態、8MiBの回収、再起動の中断と繰り返しを確認した。15件が通過し、実行中の余分欄を通した修正前コードで負対照が失敗した。

### cross R1

CHECK: ok
FINDINGS: 0

定義から現在の文書、実行スナップショット、回復、結果の確定、保存と起動の順を確認した。

## R1 — 独立最終レビュー

CHECK: findings
FINDINGS: 3

- [must] 現行文書・入力・予約・履歴の名前付きJSONを位置配列としても解釈できる。形状を明示的に検査する。根拠 crates/schedules/src/state/wire.rs:65 と definition.rs:162 [conv:-]
- [must] 容量ぎりぎりの文書は、再起動で時刻が長くなり、回収する終了履歴がないと復元できない。復元分を登録と読取り時に確保する。根拠 crates/schedules/src/state.rs:308 と state/wire.rs:134 [conv:-]
- [should] 呼出元が大きく予約したStringを、内容だけを切り詰めて履歴や予約に保持し続ける。保持容量も上限を適用する。根拠 crates/schedules/src/state.rs:104 と definition.rs:146 [conv:-]

### T5

CHECK: ok
FINDINGS: 0

名前付きの定義と記録、動的な復元余裕、予約と結果の文字列容量を確認した。

## R2 — 独立最終レビュー

CHECK: findings
FINDINGS: 1

- [should] 公開SerdeのDraftに重複キーを渡すとValueへの変換で先の値が失われる。名前付きのマップで重複を検査する。根拠 crates/schedules/src/definition.rs:245 [conv:-]

### T6

CHECK: ok
FINDINGS: 0

公開Serde経路が名前付きマップを使い、定義と内部の種類・対象の重複を拒否する。公開parseの型とサイズの検査を確認した。

## R3 — 独立最終レビュー

CHECK: ok
FINDINGS: 0

製品2c4986aの名前付きSerdeと重複キー、容量を使い切らない復元、実行IDと時刻・保持上限、隔離配布用21件と負対照を確認した。
