# タスク: native artifact cleanup

## 方針 / 順序
root直列。T1で通常性能依存を直接解除して検証・local commit、T2で純削除/現在資料を同期しcross/local commit、T3はtest/review/deliverで消化。新実行サービス/永続状態/共有状態なし、既存guard移動と純削除のためresearch/architecture省略。旧artifact多数の削除を通常機能変更から分け、1つのnative cleanup leafで受入する。途中pushなし、leaf後に親T3を閉じN1へ継続。

## リスク / 検証
参照checkout/実state不変更、出力は/tmp新規だけ。Node sourceは性能測定専用でcurrent byte一致受入にしない。未使用installer/fixture変換helperは移さない。VTE/alacritty元license、Git/.aidev履歴と測定rawを残す。compactCell/Row/native35試験の実装変更なし。

- [x] T1: 性能生成toolの依存をcurrent性能moduleへ直接切替
      対象: design A1–A3、tools/perf/reference_engine.mjs、new output_boundary.mjs/output_boundary.test.mjs/reference_sources.json、現workのroot source identity/正負/child3scenario証跡
      依存: なし
      AC: AC1, AC2, AC3
      点検: output隔離/producer-consumer/source guard重要taskcheck、Node guard/CLI拒否/既存出力保護・全3scenario child起動/nativeprobe、local commit
- [x] T2: 未使用旧artifactを物理撤去し資料を同期
      対象: design A4–A5、tools/compat全26trackedfile、fixtures/contracts全4file/binary-frames.json/extension-lines.json、third_party/vte/LICENSE-xterm、docs/compat.md→extensions-host.md/migration/contracts.md削除、terminal-core/owned notices/親tasks/progress/README/.gitattributes、current native-json/extensions-{rpc,registration,trust,state,host}.md（D2）
      依存: T1
      AC: AC1, AC2, AC3
      点検: root削除一覧/全active consumer監査/全consumer compile/fmt/node/Python関連試験、docsと純削除はcrossへ、local commit
- [x] T3: committed外部smoke・fresh final・local着地（test/review/deliver）
      対象: 現worktest-result/review/state/metrics、外部worktree、native親T3とdocs進捗
      依存: T2
      AC: AC1, AC2, AC3
      点検: native14入口/fresh final・修正差分再review、親T3完了記録、次N1開始
