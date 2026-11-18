# 作業計画 — サブエージェントの報告

既存の会話報告の上で、型と状態、現実行と認証、CLI、配布確認を順に実装してコミットする。

- [x] T1: 子の報告形、最大256件を持つ状態、先頭64件のスナップショットを追加する。
  対象: `crates/protocol/src/{lib,agent_report,pane_invocation,subagent_report}.rs`、新しい子報告を接続口へまだ通さない `crates/server/src/runtime/panes/hub.rs`。
  依存: なし
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 親会話の境界、型、件数、受理順と旧イベント拒否。
  検証: 親だけ／未知の終了は未報告、開始・重複・終了でreportedの0、同じrun・親の再開保持、親の切替/終了からの再開で初期化。256件後の枠再利用とcount_incompleteの維持、先頭64件とエスケープの上限、不正値と従来報告・statusのwireを確認する。
- [x] T2: 現在の実行と親会話に結線し、専用の読み取りを認証済みHTTPで提供する。
  対象: `crates/server/src/runtime/{panes/hub,panes/mod,panes/tests/agent_reports,panes/tests/subagent_reports,http/agents,bridge/service_tests}.rs`。
  依存: T1
  AC: AC2, AC3, AC4, AC5
  点検: 通常認証、同一runと親、共有する専用4枠、期限と退役、最大符号化。
  検証: 実Unixと通常ログインの読み取り、Aの正しい資格がBへ流用されないこと、Cwdでの推測をせず別親・旧run・終了・削除を扱うこと。親と子の読み取りを合わせて4枠で保持し、5番目で429、切断後とログアウト後を回収する。接続を維持してHubで期限を超えた場合は報告を開示せず、実際の回収後に枠が戻ることも観測する。実ブリッジ資格、24KiB・先頭64件、現在の親報告と担当観測の回帰を確認する。
- [x] T3: Claudeの公式stdinから開始・終了を抽出する。
  対象: `crates/sodactl/src/agent_hook.rs`、`crates/sodactl/tests/agent_hook.rs`。
  依存: T2
  AC: AC1, AC2, AC4, AC5
  点検: 32/128KiBの条件、500msを維持、公式入力のメッセージやパスを渡さない。
  検証: 実プロセスへ公式の開始・終了、種類のコロン/UTF-8、不正なID、閉じないstdin、最大長の終了、32KiB超の開始・親報告・Codex入力、上限内の正規形をCodex指定で送ってもソケット接続せず無出力、128KiB超の終了を送り、接続・無出力と既存CLIの回帰を観測する。
- [x] T4: 設定例、恒久スモークと独立検証を完成させる。
  対象: `docs/agent-reports.md`、`scripts/{smoke,smoke_pane_invocation.py,smoke_machine_bridge.py}`、`.aidev/config.yml`、検証記録。
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6
  点検: 文書と起動確認は横断点検に含め、独立最終レビューと修正の再レビューを行う。
  検証: 同じ親会話の報告、Claudeの実子フック形式、通常HTTPの未報告・件数・種類・終了、同じ会話の再開保持、別の親と古い終了、通常再起動後の新run。別ペインの資格流用とSSHブリッジ、負対照、隔離worktreeの配布バイナリを確認する。
- [x] T5: 明示停止を受理した時点で現在会話と子一覧の保持領域を解放する。
  対象: `crates/server/src/runtime/panes/{hub,mod,stop_jobs,tests/subagent_reports}.rs`。
  依存: T2、T4
  AC: AC3, AC4, AC6
  点検: 現行runを停止できる資格、実際の停止と保持状態、期限/退役の既存動作。
  検証: 親・子が保持される実PTYを明示停止し、他の状態照会やStartでの遅延退役を起こす前にHubの保持情報が消えることを確認する。解放判定を外した負対照、独立した再レビューと配布用起動確認を行う。
