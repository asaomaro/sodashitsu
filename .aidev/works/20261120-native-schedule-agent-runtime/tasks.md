# タスク · 現在のエージェントへ予約指示を送信

- [x] T1: 予約コアで指示を検証し、配送不明の履歴を保存する。
  対象: crates/schedules/src/{definition,definition/tests,state,state/wire,state/tests}.rs
  依存: なし
  AC: AC1, AC2, AC3
  点検: 指示のペースト境界と一貫したJSON結果は独立点検する。
  検証: 現行Draftの16KiBちょうど、16KiB+1、NUL、制御文字、空欄、入れ子のペーストマーカーだけと混在、改行・タブを固定値で検証する。実行履歴のunknownをagentだけで受け付け、exit_code付きやコマンドへの流用を拒否する。同じIDを保存→復元して照合する。
- [x] T2: 追跡付きの二段書込で16KiBの本文を実PTYへ送る。
  対象: crates/pty/src/{model,linux/mod}.rs、crates/pty/tests/common/mod.rs、crates/server/src/runtime/panes/owner.rs
  依存: T1
  AC: AC1, AC2
  点検: 入力上限と順序、通常の入力上限の回帰を独立点検する。
  検証: 16KiBちょうどのUTF-8、両マーカー、1秒後のEnterを実PTYの受信から比較する。認可の失効で初回ゼロバイト・本文後はEnterなし、通常入力8KiB+1拒否を確認する。
- [x] T3: 現行エージェントと物理PTYにローカル実行の権限を結び付ける。
  対象: crates/server/src/runtime/{agents/binding.rs,panes/{mod,hub,owner,prompt_input,work_binding}.rs,panes/prompt_input/,schedules/store.rs,pane_invocation/test_reporter.rs}
  依存: T2
  AC: AC2, AC3
  点検: 物理確認、ローカルの持続権限と既存の遠隔認可を独立点検する。
  検証: 通常runの公式報告とペインのSourceから現在の会話を取得する。実TTYで保護欄と手入力のようすを変え、前面・画面・run・会話・期限・停止と実書込みを照合する。以前の予約実行IDが別runへ届くことを拒否し、正規の新規割当で同じペインの新会話が選べることを確認する。予約実行からしか得られない権限を別runや通常RESTへ流用できないことを照合する。通常・遠隔観測が既存の物理2枠を使用中は予約も同じ枠に従うことと、既存の遠隔追加入力を確認する。貼り付けモードなしの改行・タブは製品の送信準備で拒否し、PTYのゼロバイトを照合する。
- [x] T4: 予約の割当・REST・停止と配送履歴を接続する。
  対象: crates/server/src/runtime/{mod.rs,schedules.rs,schedules/,panes/{mod,prompt_input,source}.rs,panes/prompt_input/,agents/binding.rs}
  依存: T1, T2, T3
  AC: AC1, AC2, AC3
  点検: 永続化から物理配送までの順序、認可と共有4枠は独立点検する。
  検証: 通常ログインのRESTで存在する端末ペインと各トリガーを登録。担当固定後の保存を止めている間はPTYのゼロバイト、revisionと履歴の不変を観測する。保存を失敗させてもゼロバイトとし、保存成功後だけ配送を許可する。元のログインの失効後も自動予約を配送する。コマンドとエージェントの実行を合わせて4件保持して、五件目の手動409、自動待機、1件の解放後の自動開始を観測する。不適切な端末・他資格を拒否し、送信済み・失敗・中断・不明を同じ予約実行IDで照合する。
- [x] T5: 実Codexの前面グループを有界なスレッド観測で見つける。
  対象: crates/pty/src/linux/observation/{proc,tests}.rs
  依存: T4
  AC: AC2, AC3
  点検: 物理観測の負荷上限と既存の安全境界を独立点検する。
  検証: Linuxの隔離PTYで96スレッドを観測し、従来64件でLimitになった生出力を残す。129スレッドは引き続き拒否し、同じ観測・前面・期限を使う。
- [x] T6: 両エンジンの隔離Linux配布動作を受け入れる。
  対象: scripts/{smoke,smoke_schedule_agent_runtime.py,smoke_machine_operator_real_input.py}、docs/schedules.md、親台帳
  依存: T1, T2, T3, T4, T5
  AC: AC1, AC2, AC3
  点検: 全体点検で確認する。
  検証: 通常認証のAPIから正規の公式フックを持つ実Claude Codeと実Codexへ同じペインrunで予約。hook会話とモデルの予定入力一回、履歴の実行IDを対応付ける。異常復元の保存イメージでは旧実行IDを中断にし、無配送と正規の次回の新IDを確認する。

- [x] T7: 予約のEnter直前まで端末の承認画面を確認する。
  対象: crates/{agent-observation/src/{lib.rs,screen.rs,detect.rs,detect/tests.rs},pty/src/{lib,linux/{io,mod}}.rs,server/src/runtime/{panes/owner.rs,panes/prompt_input/,schedules/agent_tests.rs}}
  依存: T1, T2, T3, T4, T5, T6
  AC: AC2, AC3
  点検: 前面画面の最終確認と本文・Enterの書込み順を独立点検する。
  検証: 同じ実PTYと公式会話のまま、本文後の承認画面でEnterを拒否し同じ予約実行IDを不明にする。通常の入力欄再描画では本文とEnterを送り、未処理の物理出力中のEnterを止める。

## テスト方針

実際の通常APIから登録・手動・自動の出入口を確認し、保存された実行から物理書込みと履歴へ進める。ペースト境界、既存の実行ID、空欄、本文後の失効の各回帰に対して、修正前または該当境界だけを除いた試験の失敗を保存する。配布試験は独立worktree、専用HOME、ローカルテストモデルと公式フックを使い、サーバー全体に加え前workのCodex・Claude Code追加入力の関連回帰を含める。
