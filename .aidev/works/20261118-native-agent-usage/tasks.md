# 作業計画 — 現在のClaude Code・Codexペインの利用状況

- [x] T1: 数値の型とClaude・Codexの有界な行解析を実装する。
  対象: `Cargo.toml`、`Cargo.lock`、`crates/protocol/src/{lib,agent_usage}.rs`、`crates/agent-usage/{Cargo.toml,src/{lib,claude,codex}.rs}`。
  依存: なし
  AC: AC1, AC2, AC4
  点検: 完全な行と厳密JSON、応答IDと重複、各エンジンの数え方、partial、応答に残してよい値。
  検証: 実形状、多数の応答、主と子、欠損・無効・synthetic・重複、Codexの直近と累計、モデルの制限、JSON限界。
- [x] T2: 現行の親報告から実ファイルを有界に特定し、検証して読む。
  対象: `crates/agent-usage/src/{lib,source}.rs` と `source/{claude,codex,tests}.rs`、`crates/agent-usage/Cargo.toml`、`Cargo.lock`、`crates/persist/src/{file,operation}.rs`。
  依存: T1
  AC: AC1, AC2, AC3, AC4
  点検: 私用の根と親FD、単一リンクと同一FD、Codex先頭の同一ID、名前・訪問数・読取り量・範囲と安定性。
  検証: 専用HOMEの実記録、別親、最新の候補、子の境界、リンクと特殊ファイル、列挙・範囲・期限、内容の採用と非変更。
- [x] T3: 実Hubの現行run、その親会話と通常HTTPを結ぶ。
  対象: `Cargo.toml`、`crates/server/Cargo.toml`、`Cargo.lock`、`runtime/{mod,transport,agent_usage,http/agents,panes/work_binding,panes/tests/{agent_reports,usage_cancellation}}.rs`。
  依存: T1、T2
  AC: AC1, AC2, AC3, AC4
  点検: 通常Cookieと実Caller、Hubの現行報告、受付枠、期限と切断・失効・停止、返答前の再確認、ブリッジ拒否。
  検証: 実ペインと通常HTTP、報告と別ペイン、旧run・別会話、I/O競合と期限、終了と実回収、secret・パス・プロンプトの非公開。
- [x] T4: 使い方、負対照、配布用の実起動と最終独立レビューを恒久化する。
  対象: `docs/agent-usage.md`、`scripts/{smoke,smoke_pane_invocation.py,smoke_machine_bridge.py}`、`.aidev/config.yml`、検証記録。
  依存: T1、T2、T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 専用の記録と通常利用、実フックの形、回帰と検証の再現性。
  検証: 独立ビルドと実PTyで利用状況、未報告と各結果、会話更新、ログの非変更、実ブリッジ拒否、負対照、strict検証。
- [x] T5: 最終レビューのリンク拒否、長すぎる空白行・未完の空白行、I/O中の取消を検証する。
  対象: `crates/persist/src/file{.rs,/directory.rs,/directory/tests.rs}`、`crates/agent-usage/src/{lib,source}.rs`、`crates/server/src/runtime/{agent_usage,panes/tests/{agent_reports,usage_cancellation}}.rs`、検証記録。
  依存: T4
  AC: AC1, AC2, AC3, AC4, AC5
  点検: リンクを開かない経路、所有枠と失効・期限、異常な行の扱い。
  検証: 負対照と配布用再検証、通常HTTPから実workerの取消と枠の回収。
