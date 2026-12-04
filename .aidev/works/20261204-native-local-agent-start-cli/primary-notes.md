# root一次照合

- P1: 固定TS /workspaces/sodashitsu-main-live-assistant-agents HEAD176b20258b2082fa92b70abebc07e08e3023caef、agent/agentStart.ts::checkShell/buildStartLine/quotePosixArg/startInput、AgentStarter.ts::start、CLI commands/agentStart.ts::runAgentStartを直読。前面PGID=root shell PIDかつshellだけ、POSIX固定list、引用後4000byte、CtrlC→200ms→lineclear/paste+CR、書込直前再確認、CLIのready待機。旧名前/wire/Windows補助は無条件コピーしない。
- P2: native runtime/panes/hub.rs::start_terminalは停止paneの保存cwd/shell再開、workspace CLI createは新workspace、protocol/graph_pane.rsは既存tabへの新pane追加。既存shellへの普通CLI起動はない。pane labelの持続性とagent instance名は別物。
- P3: pty/linux/observation.rs::ObservationProbe::{root_shell_directory,sample,has_root_foreground}/posix_shell_name/ObservationSample::{pin_images,processes}/ProcessObservation::{pid,take_input_image}/ProcessImageを直読。owned rootのsingletonとPOSIX listを既に判定し、OS証拠の型がある。proc parser再発明は不要。
- P4: runtime/panes/fork_child.rs::ForkWrite::wait_for_shell、owner.rs::PromptVerification::start_fork_input、ws/agent_fork.rs::fork_commandを直読。静穏出力sequence、bounded worker、POSIX単引用符escape、tracked write/期限/実体再確認が既存。fork固有のsource/report/newpane権限は流用しない。
- P5: tasks/src/file.rs::InitialLaunch::{interactive,revalidate,program,args} とoperator_requests/graph.rs::graph_catalogを直読。既存native interactive launcherはClaude/Codex、program解決とdirectory検査を提供し、引数は空。今回の明示argsは固定shapeで別途引用が必要。
- P6: 通常prompt071c377bとmainf13aac3bで追加したBindingScope/ordinary WSの入力gate・結果相関・CLI自己pane拒否を再利用候補とする。shellにはeditable_composerを流用しない。エンジン起動後のKind/State判定には既存agent-observationを使う。
