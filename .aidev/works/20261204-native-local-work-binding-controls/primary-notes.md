# Root一次資料照合 — 会話固定とメモの通常操作

製品ソース基準main bb43022a5f21b6bf5b954a5286b7a40722f0414e。現branchは要件のみ656994b9。固定TSは`/workspaces/sodashitsu-main-live-assistant-agents` HEAD176b20258b2082fa92b70abebc07e08e3023caef、read-only。以下はrootが原文を直接読んだ事実で、委譲したSolの内部棚卸しを一次資料照合の代用にしていない。ここにない外部事実を断定しない。

## 既存Rustの契約と所有

- P1 `crates/protocol/src/work_binding.rs::{Scope,Action,Request::parse,Status::encode}`: Scopeはworkspace/pane/runの完全UUID。Read、Set(target_workspace_id,expected_revision nullable)、Clear(expected_revision)。本文/出力1KiB、strict shape、状態unbound/awaiting_report/ended/stale/bound、boundだけtarget workspaceを返す。client向けfull decodeは無い。現在のwireには確認画面で見たreport revisionや対象PJのexpected epoch/実体はない。
- P2 `crates/server/src/runtime/http/work.rs::{routes,binding,binding_error}`: Linux cookie-only通常認証POST /api/v1/work/binding、bridge actorはnotfound、inputでCallerGrant。Errorをwork系有限codeへ写す。OutcomeUnknownは503 work_binding_outcome_unknownとしてextensionでも区別する。`http/work/memory.rs::{execute,limit}`はPOST /api/v1/work/memory、2MiB、bridge拒否、ResourceLimitを413 work_memory_limitへ写す。
- P3 `runtime/work_binding/mod.rs::{Broker,Command,submit,admit,run}`: 既存4slot・5sec。admitで通常同runtime CallerGrantとactualagent scopeを確認し、HubからBindingScopeを捕捉する。submitはowned jobをspawnし、HTTPfuture dropはCancelOnDropでsignal化。writeは共通writer lock、StateFiles poolを使い、commit進行のdeadline/cancelでは不明を返して実IO settlementまでslotを保持する。実効果がnoneでなければ原失敗をOutcomeUnknownにするがauth失効はauthを返す（clientが送出後401を未送出と誤分類してはならない）。
- P4 `runtime/work_binding/transaction.rs::{Project::{capture,capture_exact,verify,pin,target,same_instance},Job::{live,plan,perform}}`: Projectはtargetworkspace/Source epoch、設定path、stat+stable directory handleのProjectInstanceを持つ。commit前/返信前までSource epochと実体を照合する。SetはCAS固定revision、現在のCore(Claude/Codex) report engine/session、対象PJを捕捉し新UUID revisionで保存。ClearはCASとlive runを必要とし、古い会話の固定も明示的に除去できる。Inspectはunreported/ended/違うsession/PJ実体差替えを状態として返す。
- P5 **受付前の確認意図が未結線**: P3のproof捕捉とP4のtarget project捕捉は要求到着後。同一runで会話が変わってからSetが到着すると新reportへ固定しうる。対象workspaceのPJが確認後に変わってから到着すると新PJへ固定しうる。内部処理中のSource/Hub guardが強くても、この前段の意図は保証しない。UIとCLIの画面確認には別途server照合が必要で、client直前readだけではHTTP転送遅延を閉じられない。
- P6 `runtime/panes/work_binding.rs::BindingScope`: actual Target/BindingRun、Weak RunSendGate、UUID report_revisionとState、origin/probesを所有する。check_snapshot/check_live_run/check_live_report/check_report、report_ended、publish_report_for_sessionが既存。`report_revision()`はprivate runtime内で取得可能。生のsessionIdやdirectory handleを公開する必要はない。物理接続のleaseと認証sessionを分けたpublish経路がある。
- P7 `runtime/caller.rs::CallerGrant`: 実AuthService/Clients/secretの通常session能力。owner()はVerifier、belongs_to/owner_current/check/check_connection/connection(id)を提供。Debugはsecretをredact。connectionチェックと一旦受理したIOのsession所有は別の寿命として扱える。
- P8 `runtime/work_binding/document.rs::{Binding,Document}`: current on-disk document version1、pane→bindingのBTreeMap、MAX_PANES、1MiB。保存されるrevision/engine/session/target/project/stat/handleはauthorityではない。通常再起動後にlive reportとPJ実体を再検証して利用する。今回の確認意図を保存済み状態へ足す必要は未確認で、初回移行/互換は不要。
- P9 `crates/protocol/src/work_memory.rs::{Name,ContentVersion,Text,Action,Request,Reply}`: 本文256KiB、名前ASCII先頭英数字128byte/OS予約名・末尾dot拒否、200件、HTTP/response2MiB。RequestはScope+binding_revisionとlist/read/write。Writeはexpected_version nullable+UTF8 text。Reply::parse_fieldsは要求action/nameとの対応、strict残field、sorted unique list、型/予算を検査するが外側version/binding_revision/actionは呼出側で別検査が必要。read本文とcontent_versionのhash一致も呼出側で確認できる（P10のVersionを再利用）。
- P10 `runtime/work_binding/memory.rs::{version,Access::{read,write_candidate,write},operate,perform}`: workspace-files Version SHA256を再利用、private Areaのowner/mode/no symlink/no special/bounded stable read。新規/更新はexpected content versionを照合し、同一内容なら同版のno-op。新規200件上限、version競合、原文UTF8を守る。commitでbinding/report/PJ/private directory guardを再確認し、IO効果とunknownを区別する。メモ保存の独立operation journal/status APIは無い。結果不明は固定と同名メモの再読取で現在状態を観測し、誰の保存かまで断定しない。

## 通常の利用入口、UIパターン、試験

- P11 `crates/sodactl/src/main.rs::main`: `workspace`はnormal前置dispatch、work handoff/exec/mcpは専用、残りworkはproject_read（operator）。同moduleはMemoryAction/project_memoryのpane操作・observe_memoryを持つが、Query::parseはmemoryを受けず、observe_memoryはwork_mcpから呼ばれる。したがって既存operator MCPのmemory経路はある一方、`sodactl work memory`というCLIの既存割当は無い（型/関数の存在だけでCLI実装済みと誤認しない）。normal binding/memory dispatchは未実装。`machines.rs::Server::{connect,request}`は既存TLS/CA/Originと通常session cookie。`workspace.rs::Error`はphase/knownIDをstdout/stderr/exitへ分離し、`workspace/project.rs`はlive welcomeIDとWS keepalive中のHTTPを実装済み。新しい経路でoperator権限へ暗黙に落とさない。
- P12 `crates/tui/src/connection/local_workspace.rs`はbounded HTTP/strict headers、通常session/physical managementIDを使うcatalog/config、file6。`view/tab/local_workspace.rs`はSignalsにdraft/knownsave/configとownedjobsを置き、cancellable readとsent mutationの寿命を分ける。既存のrun前後proof・pause/restore・same-run/new-run明示選択とACKが利用可能。confirmed TargetChangedとUnknownを区別する直近修正を維持する。
- P13 確立した操作パターンの照合: (a)現行local_workspace/ui.rsはEsc階層、既定Continueのdirty確認、Ctrl+R記録、generation境界、editorのplain Enter。 (b)schedule.rsは有限一覧/Target/Draft/確認/worker結果を分け、通常overlay復帰を使う。(c)固定TS CLI work.tsはbind/status/unbindとmemory list/read/write(--version)を区別し、対象を引数とinspectで明示してbind結果に対象/agent instructionsを返し、後続を固定scopeに限定する。PJ交代時は手元へ代行せず停止という方針。TUIで(a)(b)を優先し、TSのremote wireや互換quirkはコピーしない。開く/取消/確定/キーボード/フォーカスは(a)の実装済み規範を再利用できる。具体キーはdesignへ送る。
- P14 `local_workspace/editor.rs::Editor`はraw UTF8とCRLF atomic cursor、TAB4/Unicode width、per-editor preferred EOLを保持。現MAX_BYTESは512KiBのfile用定数。`render.rs`は同じsafe display文字幅でcrop/cursor可視を扱う。memoは256KiBなのでこの上限を誤って拡大しない形で既存editorを再利用する必要がある。別editorの再発明は不要。`input.rs::route_key`ではprefix b/Bの割当は現時点で無いが、確定キーはdesignで決める。
- P15 `runtime/http/work/{binding_tests,memory_tests}.rs`、`work_binding/tests.rs`、`work_binding/memory/tests.rs`、`panes/tests/work_binding_scope.rs`が既存のauthority/partial HTTP/unknown/real rename/auth/状態とscopeの限定試験。`scripts/smoke_pane_invocation.py`の--work-binding/--work-memoryは実PTYとreport-hookを前提にHTTPで固定/メモ/再起動・差替えを確認するがnormal binding CLIではない。`scripts/smoke`の同入口は広いserver/protocol/CLI test+buildを再実行するため、新workは固定normal pairの専用入口で重複実行を避ける。
- P16 `scripts/smoke_terminal_local_workspace.py`と`smoke_terminal_workspace_management.py::{setup,launch,one_outer_read,frame,normal,fence}`は新しい通常両入口/実内外PTY/HTTP遅延/実入力境界のfixtureを再利用できる。committed外部worktreeで固定pairを実行し、root設定をexact復元する前workの正式証拠がある。

## 固定TSの読取り（rootが直接照合）

- P17 `packages/cli/src/commands/work.ts:12–16,29–64,68–100`: pane bindingのlookup、online machine/workspace/PJ/kind/inspectの固定、bind/status/unbind、明示した固定scopeのskills/file/exec/memory/handoff。agent instructionsは組込みツールやMCPをredirectしないと明記。今回は同一Rust serverに限定し、SSHRPC/会話転送を一緒に実装しない。
- P18 `packages/server/src/work/WorkContext.ts:26–56,78–110`と`packages/protocol/src/work.ts:9–18,51–61`: serialized binding persistenceはsourceSessionとkind、target folder/root/identityを保持し、scope再照合。memoはversion/guard/atomic publicationと有限text。現Rustはより強いcurrent run/report/PJ physical proofを持つので既存primitiveを利用し、旧id/optional互換やfirst migrationを移植しない。

## Designへ送る未決定（事実と区別）

1. 確認前の元report/PJ実体の意図をserverへ束縛する方法。既存BindingScope/Project/Caller/Connectionを再利用し、opaque有限prepare ticketまたは期待token等の最小案を比較する。raw sessionやphysicalhandleの公開、恒久的な互換routeや無制限registryは不要。
2. normal binding/memo CLI名とTUI入口、既存operator workとの分離、共有strict DTOの配置とfull outer parse。
3. memo保存のknown対象/版/本文hashとunknown/observed/dirtyの条件、SentIO保持、再照会と明示再読込。既存APIにoperation journalは無く、同名readの観測結果を自分の成功の確証にしない。
4. editor/renderの再利用と256KiB cap、source/report/target/physical epochをまたぐ返答と入力の退役、normal return/ACKの既存ルールの維持。

## 追加アンカー（root追読）

- P19 `crates/tui/src/connection/tab.rs::Endpoint::{read_selection_state,workspace_choices,read_tab_state}`: 現在の通常管理接続から有界なSessionDocument/WorkspaceChoiceを取得する既存経路がある。target workspace一覧のために新たなAPIを作る必要は未確認であり、この既存状態から設定PJとlabelを選択候補に使える。read_selection_stateはOPEN_DEADLINE付き。
- P20 `crates/server/src/runtime/http/work.rs::error_parts,known_bridge_error` の現行対は401 authentication_required /404 work_not_found /400 work_invalid /409 work_stale,work_changed,work_unsupported /429 work_busy /504 work_timeout /503 work_cancelled,work_io,work_internal。binding_errorの503 work_binding_outcome_unknown、memoryの413 work_memory_limitも区別する。通常HTTP共通preflightによるOrigin/Host拒否の有限対も既存workspace/clientから再利用し、statusや未知bodyだけで確定拒否・未送出と推測しない。

- P21 root実行の実装前基線: 隔離namespaceの既存`smoke_pane_invocation.py FIXED_SODA FIXED_CLI --work-memory`が3.716秒で全経路PASS。実PTY/report-hook/通常HTTP、現在固定版、memo create/update、独立pane、restart/rebind、physical replacement拒否。新しいnormal CLI/TUIの受入ではない。[生証拠](test-result.md#実装前の基線新機能の受入ではない)

- P22 `crates/tui/src/input/extended.rs::ExtendedKey::{allows_workspace_open,allows_local_workspace}`とinput.rs CSI-u分岐: 現prefix開口のCSI-u受入はwだけ。別キーを設計するならplain byteだけでなくCSI-u prefix開口/編集control/pasteのmodal上限も結線する。`view.rs::Controls`のLocalAction列挙は通常tab以外で新操作を起こさない境界、`interactive.rs`のroute/overlayが元PTYへ入力を渡さない境界。実装タスク対象にextended.rsとこれらのconsumerを含めて未計画探索を避ける。
