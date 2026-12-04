# 調査 · 通常CLIの既存shell起動

rootが固定TS HEAD `176b20258b2082fa92b70abebc07e08e3023caef` とnative実装を直読した事実は [primary-notes.md](primary-notes.md) P1–P6。外部資料への照合を委譲していない。

## 結論
既存の新workspace/newpane・停止pane再開と、現在の空きshellへの起動は異なる操作。現行native launcher・OS証拠・普通WS入力・通常観測を繋ぐ。新proc parser、一般shell runner、fork固有権限、agent名寿命を追加しない。

## 実装アンカー
- A1 入力/引用: 固定TS `agent/agentStart.ts` のsingleton shell証拠、POSIX list、quote-after4000B、CtrlC→200ms→CtrlE/CtrlU→paste+CR。native `protocol/agent_keys.rs::Outcome` とCLI `agent_keys::reject_self`、`graph_reads::current_fork_source`。
- A2 OS/解決: `pty/src/linux/observation.rs::ObservationProbe::{root_shell_directory,sample,output_sequence}` と `ObservationSample::pin_images`、`ProcessObservation::take_input_image`。`tasks/src/file.rs::InitialLaunch::{interactive,revalidate,program}` がClaude/Codexとowned cwdの解決を既に提供。root shell判定のprivate helper共有で同じ採取の像を使える。
- A3 入力所有: `runtime/panes/fork_child.rs::ForkWrite::{prepare,with_current,wait_for_shell}`、`owner.rs::PromptVerification::start_fork_input`、通常 `ws/agent_keys.rs::Pending` / `panes/agent_keys.rs`。fork専用authorityは使わない。InputGate内callbackからmanual mutexを取るとmanual enqueueとの逆順になるため、同じInputGateによる直列化とatomic世代照合を維持する。
- A4 ready/入口: `sodactl/src/agent_monitor.rs::{observe,agent}`、`agent_prompt.rs` の期限/既知write保持。`scripts/smoke_cli_agent_keys.py` と `smoke_agent_monitor_cli.py` の私有実PTY/CLI起動方式、`docs/agent-observation.md`。正式結合一回、対象releaseのみ。

## 実装時の注意
- CtrlUだけではカーソル後方が残る。既存TSのCtrlE→CtrlUを保つ。interrupt1Bとcommandを分離し、第一段だけ届いた結果も失わない。引用後上限はprogramパスを含める。
- 同runで書込後に指定engineを観測しても、この要求がその子を起こしたというOSの因果証明にはならない。readyは最初に観測したinstanceの入力待ちという明確な意味に限定する。
- 実credential/実サービス/モデルへ接続しない。所有証拠の検証はUIDを変えないprivateHOME/tmpで行う。
