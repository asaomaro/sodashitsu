# root一次照合

- P1: TS固定参照 `/workspaces/sodashitsu-main-live-assistant-agents` HEAD176b20258b2082fa92b70abebc07e08e3023caef、packages/cli/src/commands/agent.ts::runAgentList/runAgentRead/runAgentWaitを直読。一覧はagent付pane、readは可視画面末尾、waitは初回instanceIdを固定。旧wire/ANSI再現は不要。
- P2: crates/agent-observation/src/model.rs::Request/Reply/Agent/State/Status、lib.rs public exportsを直読。Replyはexact workspace/pane/run、agent.id、state、fresh_atを持つ。状態unknownとStatus::Observed以外は成功待機条件に使えない。
- P3: crates/server/src/runtime/http/agents.rs::routes/observe、crates/sodactl/src/agent_read.rs::observe/parse_observation。通常認証POST observe。CLI既存observeはHTTP429のみ最大3回250ms再試行、応答のtarget一致を確認する。新CLIの全体deadlineはその外側にも必要。
- P4: crates/server/src/runtime/panes/graph.rs::observe/Run::from_report、crates/sodactl/src/graph_reads/wire.rs::Projection。graphはcurrent pane/run列挙を提供するがagent欄はreport由来、全process検出の一覧ではない。agent欄nonnullだけでlistを作ると未報告agentを落とす可能性。全running terminalに既存observeを行う設計を検討する。
- P5: crates/server/src/runtime/http.rs::pane_info、runtime/panes/hub.rs::Operation::Info/Slot::info、panes/snapshot.rs::PaneInfo/TextSnapshot。GET api/v1/panes/UUIDはpane/run/statusと可視screen文字行。run識別が同時に返る。最大snapshot文字512KiB、hubの返却サイズも制限する。
- P6: crates/sodactl/src/machines.rs::Server/read/PANE_BYTESを直読。普通のServer設定とHTTPを利用可能。既存pane読取はpane_infoの上位7fieldを検証、terminal内部まで型検証はしていないので必要な画面fieldを今回検証する。
- P7: crates/sodactl/src/ws_client.rs::Socket、management-client::Method::GraphRead既存。既存graph readワイヤdecodeとUUIDselectorを最小の可視性変更で共有する。state_readは保存documentでありlive一覧の代用にはしない。

- P8: runtime/agents.rs STARTS_PER_SECOND=8、RUN_INTERVAL=250ms、domain MAX_PANES=64、agent-observation::limits FRESH_MS=5000とtracker::Current/ReadinessIdentityを直読。公開agent UUIDは短期観測の連続性であり永続identityではない。waitは短間隔観測し初回UUIDを置換しない。listは逐次間隔を空けて全体期限を設定する。
- P9: scripts/smoke_agent_observation_runtime.py / agent_read_cli_fixture.pyを直読。私有codex名のcatコピーとscreen fixtureを実PTYで動かし、通常sessionとnative_wsのinputでidle画面を作る既存道具を再利用できる。
