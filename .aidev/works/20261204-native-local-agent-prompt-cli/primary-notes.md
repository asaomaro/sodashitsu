# root一次照合

- P1: TS固定参照 `/workspaces/sodashitsu-main-live-assistant-agents` HEAD176b20258b2082fa92b70abebc07e08e3023caef、packages/cli/src/commands/agent.ts::runAgentPrompt/promptAndWait、cliArgs.ts prompt分岐、agentStatus.ts::DEFAULT_UNTIL/statusOfを直読。targetinstance固定、self拒否、送信後working/blockedをまず待つ。旧doneは未読sequence由来でnative Stateにない。旧wire/quirkは再現しないが送信済みを完了と誤認しない目的は維持する。
- P2: crates/sodactl/src/agent_keys.rs::Options::execute/reject_self、server/runtime/ws/agent_keys.rs Pending/start、panes/agent_keys.rs::Hub::agent_send_keysを直読。ordinarygrant、4UUID、bind/reobserve、binding_scopeとimage確認、InputGate、実ownerのtracked writeとwritten/partial/unwritten/unknownが既存。KeySequenceは最大256で本文送信の代用にはしない。
- P3: crates/server/src/runtime/panes/owner.rs::PromptAuthority/PromptInput/PromptVerification::finish/review_output、desktop_conversation.rs::State::desktop_promptを直読。既存protected textは空composer確認、bracketedpaste、本文とCRの遅延分割、画面と手入力/停止、PendingInput receiptを所有する。本文guardを別実装へ複写せず、新Local権限でこの処理を再利用できるかdesignで確定する。
- P4: panes/work_binding.rs::BindingScope::notice_actor/publish_run、owner.rs::BindingRun::notice_actor、owner/observation.rs::PinnedActorを直読。owned controlで前面processのproofとRunSendGateを取得できる。Desktop固有の永続bindingはlocal CLI権限として流用しない。
- P5: panes/prompt_input.rs::PromptScope/Authority/submit_promptを直読。machine/scheduled権限の入口であり普通CLIに無条件開放しない。既存agent_monitorの有限wait/readは同一性の共通処理候補だが、promptwaitは送信後活動を先に要するためidle即時判定をそのまま流用しない。
- P6: agent-observation/src/detect.rs::editable_composerを直読。Evidence::None=>falseはemptyフラグをfalseにするだけでfilled枝へ到達する。上流補助の到達不能という初期指摘は誤りとrootが判断し補助も撤回。製品不具合として修正/負対照を作る根拠はない。

- P7: 起動工程の追加一次照合でrootが再読。`pty/linux/io.rs::write_ready`はInputGate mutexを保持したままauthorize callbackを呼ぶ。一方`owner.rs::Control::Input`はmanual_input_gateを保持して`enqueue_manual`→`Pty::try_write_revoking`でInputGateを取得する。新Local::with_currentがInputGateからmanual mutexを取得するため、両経路の逆順が成立する。既存ForkNotice/Desktopはatomic世代getterを使う。ユーザーサービスを操作せずsourceで確認した実装上の問題。
