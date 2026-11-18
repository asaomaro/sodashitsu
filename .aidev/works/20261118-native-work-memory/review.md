# 独立した工程点検

## 要件 R1

CHECK: ok
FINDINGS: 0

現在の会話の固定と、固定先で同じペインが引き継ぐメモの単位を確認した。

## 設計 R1

CHECK: ok
FINDINGS: 0

JSON、固定とペインの単位、ファイルの境界と受け入れ条件を確認した。この後、実装済みの原子的書込みが同じディレクトリに一時領域を作るため、メモ一覧との順序を明確にし、再点検する。

## 設計 R2

CHECK: ok
FINDINGS: 0

同じwriterの順序、一時領域の除外と件数、現在の作業先と保存単位を確認した。

## 構造設計 R1

CHECK: ok
FINDINGS: 0

既存の作業先とメモの所有・確定の組み合わせを確認した。その後、メモ本文を読む前の受付枠を明記し、再点検する。

## 構造設計 R2

CHECK: ok
FINDINGS: 0

認証後の本文受付と、実ファイル操作の枠を分ける境界を照合した。

## 作業計画 R1

CHECK: ok
FINDINGS: 0

型、現在性、保存、HTTP、配布用起動の順と、全受け入れ条件を照合した。

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

厳密な型、名前と本文の境界、版、応答と上限を確認した。

### T2 R1

CHECK: ok
FINDINGS: 0

固定記録と既存の実Caller・run・親会話・物理実体の再利用を確認した。試験からは専用のfixtureを通して所有者を呼ぶ。

### T3 R1

CHECK: findings
FINDINGS: 1
- [must] 既存ファイルの更新と同一内容での更新でも、件数超過と不正な隣接エントリを拒否する。 — 根拠: runtime/work_binding/memory.rs [conv:-]

すべての書込みで列挙と権限を検査し、保存確定時も同じ検査を行う。既に200件ある場合の通常更新と、件数超過・リンクがある場合の拒否を追加した。

### T3 R2

CHECK: ok
FINDINGS: 0

200件の更新、201件と不正な隣接エントリの拒否、確定前の再検査を確認した。

### T4 R1

CHECK: ok
FINDINGS: 0

実HTTPの通常資格、本文受信前の受付、現行の固定と応答の境界、ブリッジの拒否を確認した。

### T5 R1

CHECK: findings
FINDINGS: 1
- [should] 作業先固定の照会が返すrevisionとメモ要求のbinding_revisionの対応を明示する。 — 根拠: docs/work-memory.md [conv:-]

照会と要求に使う各欄を明記した。

### T5 R2

CHECK: ok
FINDINGS: 0

固定照会のrevisionをメモ要求のbinding_revisionに渡すことを確認した。

### cross R1

CHECK: ok
FINDINGS: 0

HTTPの受付から現行の固定、親・run、物理PJと私用領域、確定の回収、実起動までの条件を照合した。

## 最終独立レビュー R1

CHECK: findings
FINDINGS: 3
- [must] 保存準備が中断して一時領域を残すと、次の一覧と保存を妨げる。 — 根拠: crates/persist/src/atomic.rs、runtime/work_binding/memory/directory.rs [conv:-]
- [should] 確定後に資格を失った場合の応答を実際の401と揃える。 — 根拠: runtime/work_binding/mod.rs [conv:-]
- [should] 作業先固定の手順から使用可能な作業メモへリンクする。 — 根拠: docs/work-binding.md [conv:-]

メモとは別の私用領域でファイルを準備し、回収前に中断した残存物をメモとして数えない。現行資格が失効したときは401を優先し、再ログインした利用者が実効果を読み直す。

### T6 R1

CHECK: ok
FINDINGS: 0

中断中に残る準備の場所、公開先の再確認、通常のatomic機能、認証失効後の照会を確認した。

### cross R2

CHECK: ok
FINDINGS: 0

メモ専用領域、別の準備FD、既存の認証と確定時の結果、実起動での再開まで照合した。

## 最終独立レビュー R2

REVIEW: approve
FINDINGS: 0

配布で検証した `f8227de`、残存領域の負対照、同じFSの原子的確定、準備の所有と後処理、認証失効と再取得を確認した。Rust793件と実起動2本、構成の復元と証跡のハッシュが一致した。
