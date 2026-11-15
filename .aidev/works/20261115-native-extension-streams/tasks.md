# タスク: native拡張stream

## 方針 / 順序
root直列でT1 lines/logsと全型consumer/容量式/試験をatomic置換、T2 production smoke/資料/親進捗を同期、T3はtest/review/deliverで実施。約二十fileの単独leaf、subtask化しない。各task local commit、pushは最後。

## リスク / 留意点
CRLFの余分な1byte/分割不変/overflow一回と復帰、bounded markerとprocess permit、標準UTF8の最大3byte保留/文字境界/EOF、sanitizeとbyte容量/retention計算を重要点検。全型consumerを直接変え、旧型adapterを残さない。旧JSON/登録/共通oracle資料は後続scopeで現行受入へ混ぜない。

## テスト方針
native全split・1byte chunkの行/ログ正負、exact/over/ring/tail/refuse/Debug、controller8MiB/32件LRU、process IO/停止/逆圧の隔離scoped試験。重要T1 taskcheck、T2 doc/testはcross。必要時fix-only負対照、全workspace compiler check、production native stream/lineと既存auth/domain/frames外部smoke、fresh final/修正再review。

## タスク
- [x] T1: 行framing・ログ・全consumerをnative byte/UTF8へ直接置換
      対象: extension-host src/lines.rs/logs.rs/controller/runtime.rs、process/io.rsのnative IO試験、tests/oracle.rs削除→lines.rs新規/logs.rs/controller_runtime.rs、examples/input_smoke.rs/controller_smoke.rs / research A1–A6
      依存: なし
      AC: AC1, AC2, AC3
      点検: schema/分割/上限/retention/permitのtaskcheck、native正負/process/retention scoped tests、local commit
- [x] T2: production native導線と資料を同期
      対象: extension-host/examples/stream_smoke.rs（新規）、scripts/smoke_lines.py/smoke、.aidev/config.yml、docs/extensions-streams.md（新規）/compat.md line/log節、docs/migration/progress.md、native親tasks、現work証跡 / research A4/A6
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: root旧decoder/UTF16/consumer不在audit、fmt/clippy/workspace/release、cross、local commit
- [ ] T3: 外部smoke・fresh final・local着地（test/review/deliver工程）
      対象: 現work test-result/review/state/metrics、committed外部worktree
      依存: T2
      AC: AC1, AC2, AC3, AC4
      点検: native全5入口smoke、独立最終review/修正再review、次JSON/config等cleanupへ継続
