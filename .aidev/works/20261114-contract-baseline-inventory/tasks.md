# タスク: 契約・機能・基準入力

## 方針 / 順序 / 分割
W0準備の一つのwork。source/schema inventory→その他入口/evidence→perf条件/検証を直列実装し、単一小規模tool群なのでsubtask化しない。各タスクで検証と独立点検後local commit。generator/validatorは誤ったverified判定を防ぐためtaskcheck対象、文書と素材中心部分はcross/最終reviewへ統合。全体テストはtest工程で1回、修正が必要な範囲だけ再実行する。

- [x] T1: WS runtime全key/AST出所/合成params goldenとvalidator
      対象: tools/compat/capture.mjs、tools/compat/check.py、fixtures/contracts、docs/migration/contracts.md。research A1。
      依存: なし
      AC: AC1, AC4
      点検: taskcheck（生成/検証の正確性）、local commit
- [x] T2: HTTP/CLI/保存candidate/docs入口と既存検証証跡の対応
      対象: tools/compat/capture.mjs、entries.mjs、check.py、fixtures/contracts、docs/migration/contracts.md。research A2,A3,A4。
      依存: T1
      AC: AC2, AC3, AC4
      点検: taskcheck（抽出漏れ/過大な完了判定）、local commit
- [x] T3: 固定perf条件/manifest検証、決定的ANSI corpusと採取手順
      対象: tools/perf/protocol.py、tools/perf/test_protocol.py、sample_linux.py、test_sample_linux.py、.gitattributes、fixtures/perf、docs/migration/performance.md、docs/compat.md、README.md、.aidev/config.yml、scripts/smoke。research A4。
      依存: T2
      AC: AC3, AC4
      点検: manifest validatorは独立taskcheck、cross/最終review、local commit
- [ ] T4: 全チェック/外部smoke/最終reviewと全体準備台帳同期（test/review/deliver工程）
      対象: 現work test-result/review、全体tasks.md T1と完了したbinary T2の証跡参照、docs/migration/progress.md（新規）。
      依存: T3
      AC: AC4
      点検: 実証した準備だけ更新し、service/全体ACは未完了。記録commit後次workへ継続
