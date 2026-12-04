# root一次照合

- P1 固定TS HEAD176b20258b2082fa92b70abebc07e08e3023caef。protocol/src/agentName.ts の `[a-z][a-z0-9_-]{0,31}`、model.ts::AgentInfo.name（instanceに付き、終了/交代で消える非保存）を直読。
- P2 TS session/SessionService.ts::{updatePaneRuntime,renameAgent,assertAgentNameAvailable,agentNameHolder,beginAgentLaunch,endAgentLaunch} を直読。同instanceの周期更新だけ引継ぎ、null/別UUIDへ引き継がず、rename nullで外す。全live agentと起動予約の名前が一意、更新不変なら配信しない、名前を保存しない。
- P3 TS agent/AgentStarter.ts::start とcli/commands/agent.ts::runAgentRename、cli/agentTarget.ts::resolveAgentTargetを直読。受理前予約/重複事前拒否、初回指定engine検出へ名前付与、renameは解決時UUID固定。旧CLIは名前とprefixが衝突するためNativeはUUID/prefixを維持し、名前参照を明示syntaxにする候補。旧wire/aliasの再現目的ではない。
- P4 Native agent-observation/src/model.rs::{Agent,Reply} はCopy固定物理観測（id/kind/state/evidence）、nameなし。timeline::GraphStateは入力権限でない物理遷移、名前でcompletion/approval/UUIDを変えてはいけない。owner/observation.rsはinstance所有とHeldActor/Graph採取、hub.rsのSlot/active_run/run lifetime、work_binding.rs::BindingScopeが既存境界。
- P5 Native通常agent_start（main79616c6e）は一つのslot/masterと段別receiptを持ち、CLIが全書込後に同run/firstexpectedUUIDのidleを確認する。初期名はまだない。agent_monitor.rsのlist/read/wait、agent_prompt.rsとagent_keys.rsはUUID/prefixを解決してactualinstanceを固定。agent_read.rsのget/usage/subagentsは明示workspace/pane/run方式で、位置引数の名前APIを追加するだけの便利機能を必須にしない。
- P6 Native web/src/agent-observation.ts::agentSnapshot とAgentSummaryは4field厳密観測、web/src/agent-graph.ts::GraphPaneはpane labelとreported kindでnameなし。TUI/Agent情報表示も物理観測を使う。UIは名前を文字列として表示し、pane labelの保存や出力権限を動かさない。TS webの表示箇所（PanePicker/Sidebar/dashboard等）とTUI GraphDialogの起動名利用も直読し、機能として表示名とpane labelが別であることを確認。

- P7 Native hub::agent_jobs.rs::State::agent_jobはadmissionをcheckedしownerへforward、通常caller replyはownerから直接reply channelへ戻る。mod.rs::Hub::observe_agentがその受信、agents.rs::ObservationReplyはCaller/Graphの型付き返送。Name overlayをState Hubの処理だけに置いても通常HTTP観測を通らないため、この経路を設計で明示する必要がある。owner::PinnedActor.currentはforegroundとin_groupの確認であり、実行像の再検証/UUIDfresh観測の代用にはならない。ProcessImage.executable_statusは有界workerが必要と明記されている。
- P8 GraphObservationはkindとGraphState(run/agent UUID・captured_at)を持ち、ownerからの既存graph sampling結果はHubに戻る。web AgentObservation.vueが現在観測のtext/UUIDを表示、web AgentSummary/agentSnapshotは厳密field列。TUIgraphはpane labelとreported kindを表示。名前metadataをphysical detector/timelineの真実/入力grantへ混ぜず、名前と可視instanceを一致させる経路を選ぶ。

- P9 rootがtracker.rs::{Tracker::expire,prepare,adopt_process,ReadinessIdentity,PreparedObservation::associate_readiness} とtracker/tests.rs::stale_or_future_snapshot_clears_identity_while_manual_invalidation_rekeysを直読。5秒の観測失効でCurrentが捨てられ、次の同processにも新UUIDになる。PTY ProcessImage.same_image/ProcessObservation.same_processの比較は同じcaptured process.identity+statで、I/Oなし。名前metadataの継続と一操作の短命4UUID/入力proofを分離する必要がある（既存ReadinessIdentityも入力cacheから独立した一操作の継続を持つが、名前はそのbounded操作型を長期権限として流用しない）。

- P10 rootがagents/resources.rsの既存pool処理を直読。binding.check()後にprobe.sample→binding.needs_image()→sample.pin_images→read(sample)→binding.check。binding.rs::needs_imageはnotice_image/for_input/completion、bind_notice_observationは普通read-only image追加の既存例。名前run条件は採取前に短く読むだけ、重いpinはworker/Source guard外、owner finish underSourceは取得済みcandidateのcommitのみとする。普通Callerは現状imageなしのため、名前用の条件を定義せずfinishで現像を想像してはいけない。

- P11 rootがagents/binding.rs::{Target::with_current,check_authority,Context::check}、CallerGrant::check、ConnectionGrant::publishを直読。通常Callerの権限確認は結果だけを返してAuth保護を解放し、その後のSource.with_current内でもcheck_authority完了後にoperationを呼ぶ。heldもsession_owner_currentの結果で保護を持ち越さない。Graphの枝もSource.observe_workspace内check_authority後にoperation。従って名前を許す通常Caller/Graph確定点で保持するのはSourceで、元WSのConnectionGrant.publish（clients→Auth）を一度取得できる。fork/completion/graph_input等の別grant保持枝は名前確定対象にしない。

- P12 T1実物をroot直読。Namesは上限64のVecでpane/run・所有ProcessImage・foreground・kindを保持、fresh観測のみworkspace/現在観測UUIDを更新、名前操作は割当てUUIDを再照合。Graphはreport.kindと別のnamed_agentを省略可能で投影、期限残余は1..5000ms。Web/TUIの要求開始mono期限と有限消去の結線を確認。T1 R1の前面確認位置の指摘はpublish_run内へ移動済み。Web限定187件/型検査は15.231秒 exit0。Rust限定試験は継続中。
- P13 rootが実WebのWorkspaceSession.vue::readGraphArrangementを照合。Webはgraph_arrangement_getを通常入口に使い、screen_read/readだけでは期限後の名前が更新されない。Get/Moveの現在pane投影にも同じ有界再観測を結線し、T1サーバー限定ケースで5.2秒後の実arrangement応答の名前を確認する。server crate本体のコンパイル前、依存crateコンパイル中に差分とfixtureを確定。最終reviewでこの結線差分も点検する。
- P13時刻の補正: ws/graph.rs は01:50:02、server rustc開始01:50:08、追加したfixtureは01:50:22。fixture編集がコンパイル開始後だったため、v1だけから新しいgraph確認まで通過したとは数えない。実行終了後に最終sourceのserver限定ケースだけ再実行して証跡を確定する。変更をfreezeする順序の不備であり、全Rust/Web再実行はしない。

- P14 T2一次API照合: 通常5キー/名前付き7キーの長さと項目を対応させ、通常項目+未知2キーを通さない。作者へ修正共有。CLI実物ではNameStatusと観測を元期限内で進め、knownboundとwriteを後続失敗でも保持。live名の後の新操作でworkspaceを再確認する場合と、開始済み初期名予約の固定target3を区別し、後者は移動先workspaceへ差し替えないよう作者へ共有。
- P15 TUI正式fixtureの初期headerはinput admission前に描画される。失敗TTYでgraph見出し0を確認し、既存graph/viewer/startupを再照合して、私有catとの実往復で入力開始を確認するよう修正。anchorの起動待ち条件を追加探索したためunplanned_lookupsを計2とする。診断の実行と生出力はtest-result.mdに記録。
