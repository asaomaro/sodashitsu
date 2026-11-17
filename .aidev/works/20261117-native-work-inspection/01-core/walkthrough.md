# レビューガイド: readonly inspection Core

## 変更概要 / 目的
固定PJ/engine/home/adminの規約とskill候補を、実行せず少量のmetadataから参照するCore。strict DTO、bounded YAML、pinned root/parent/file版、一覧後の選択読取を提供する。これはlibrary sliceで、実caller/Source epoch/owned service/HTTPとVueは後続子が接続する。

## 重要ポイント
- `crates/work-inspection/src/metadata.rs`: no_schema/duplicate/外部tag拒否、unknown値もbudget対象。Claudeの通常optional fieldsのみdefaultし、無効YAMLを修復しない。
- `sources.rs`: trusted startup rootsとnearest Git境界を固定。明示configured rootの不存在も保持。子alias/特殊fileを辿らず、CLIでのenabled状態を推測しない。
- `catalogue.rs`: metadata/guardだけ保持、full path順に候補を採用。source採用前にfixed rule snapshot容量を予約し、unusedを戻してからskillsを採用。空/不存在規約も保持・再検査する。
- `io.rs`/`read.rs`: root/parent/fileの実体とactual hashを再検査し、resourceは選択skill内のliteral pathだけ。global資料でも元PJの物理identityを前後で検査する。Runtimeだけが実callerへ結び付ける。
- `workspace-files::read_bounded`:既存のstable descriptor/chain検査を保ってmetadata読取上限を128KiBへ下げる。公開write Document/quotaは使わない。

## 処理フロー
```mermaid
flowchart LR
  P[trusted PJ/config] --> D[roots / Git / absent roots]
  D --> B[reserve rule guards / finite catalogue]
  B --> M[metadata / priority / actual identity]
  M --> V[reverify / DTO]
  V --> R[listed item / literal resource]
  R --> F[actual bytes/hash / final currentness]
```

## 検証 / 制限
46 unit+1 compile-fail+related16=63 unique。29 logical negatives/30 mutation variantsはactual build/named FAILED/exact source復元。fresh最終reviewはR1 should1→修正→R2 0、committed94d33の外部独立release smoke pass。詳細はtest-result/review/raw logs。実HOME/資格情報/稼働server/PTYと元repo/固定参照は不変更。

actual session/epoch/owner/TTL/queue/lease/shutdown/HTTPは02-runtime、served Vue/keyboard/focus/PTYは03-ui、統合は親へ。CLIの全設定・実行・plugin cache全探索・他OS/正式性能はこの子の受入対象外。Node版互換・初回移行処理は追加しない。
