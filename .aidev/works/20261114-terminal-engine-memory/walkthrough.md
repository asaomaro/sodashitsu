# レビューガイド: エンジンPSSの早期比較

## 変更概要 / 目的
履歴5000行を持つ多数端末でRust候補が大きくなる問題を、正式製品統合前に実測する。製品terminal内部は変更しない。72trialの予備比較と、再現・失敗記録可能な小さい測定器を追加した。

## 重要ポイント
- reference_engine.mjsは元宣言を抽出する親process。plainJS生成後に終了し、測定childへTS/ASTを混入しない。source/declarations/3package entry/childをhashで追跡する。
- engine_memory.rsは現Sessionを1/9/32個保持するrelease example。候補finite journalもPSSへ含み、画像等の負荷は測らない。
- supervisorはREADY観測→明示PID collector→NodeだけGC後phase→exit→finally回収。partial line timeout、閉じたstdinの再flush失敗でも採取済みrawを保持する。
- medianはsample→試行→3反復で集計し、natural/GC後を分離する。測定checkout HEADはbinary生成元ではなく、root build証跡を別添する。
- crossでUnicode11Addonのprovenance不足を修正した。測定済みchildの全byteは不変、72trial rawを改訂せず補足監査と新preflight検証を追加した。

## 処理フロー
```mermaid
flowchart LR
  Source[frozen declarations] --> Prepare[TS extraction parent]
  Prepare --> Child[plain JS + dependency manifest]
  Child --> Supervisor[one owned child at a time]
  Rust[release finite Session probe] --> Supervisor
  Supervisor --> Ready[validate history / dimensions / cursor]
  Ready --> Collect[proc PID + startTime PSS/RSS]
  Collect --> Raw[all phases / failures / exit]
  Raw --> Report[medians + scope limits]
```

## 主要な変更箇所 / 限界
主要codeはtools/perf/reference_engine.mjs、terminal_engine_memory.py、test_terminal_engine_memory.py、crates/terminal/examples/engine_memory.rs。結果はdocs/migration/terminal-engine-memory.md。
これはLinux単体・ASCII一括write・空/満historyの予備比較で、製品server/TUI/PTY/画像/全OS/正式CPU・遅延の完成ではない。約525MiB対417〜424MiBという結果から保持表現の省メモリ化を先行する。親T3/T12は未完了。

最終review修正では新pure helper engine_module_imports.mjsを通じ、3packageのloadをmanifestと同じentryの絶対pathへ固定した。旧entryを残すsymlink切替でも読込み先が変わらない回帰testとfix-only負対照を追加。新child hashは旧72trialのchildと別で記録し、旧rawは保持した。修正後32perf tests/外部8trial成功。
