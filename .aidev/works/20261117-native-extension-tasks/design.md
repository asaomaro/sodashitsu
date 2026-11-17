# 仕様: 拡張から新しい作業ペインへのタスク依頼

## 概要 / 設計方針
実runのAgentStart許可と現在main/viewの明示projectに限定し、prepareで確認した指示snapshotを、同じtabの新しい背景作業paneへ一度だけdirect argvで渡す。prepareは実行せず、既知IDのstartだけが保存と起動へ進む。期限後のstartは復元／新規作成しない。operator/desktop/task.promptを告知しない。

## 依拠する既存の事実
research.md F1〜F15が変更前の索引。重要な依拠先は Authority::with_pane_binding（extension-host/src/controller/model.rs:974）、Source::artifact_version（server/src/runtime/panes/source.rs:76）、apps::artifact_binding（apps/targets.rs:218）、Hub::apply_change_inner（panes/topology.rs:54）、State::publish（panes/hub.rs:178）、owner::start/spawn_owned（panes/owner.rs:127）、SelectedFile::open/stat/read（artifacts/src/file.rs）。パスは全てcrates/配下。通常SplitPaneのfocus変更、Slot::newの未起動復元、static formの8KiB上限とCLI形式はresearch F9/F13/F2〜F3。一次資料との照合はrootが行った。

## 対象範囲
- 追加: crates/tasks（current DTO/CLI argv/limits/pinned指示snapshotとbounded IO owner。認可とHub依存なし）。
- 小変更: artifacts::SelectedFileへ非権限project identity参照、domainへ非Deserializeのbackground task pane plan。
- server runtime/tasks（Broker、record、guard、Hub job）、panes（typed dispatch/未起動publish/owned activation）、現在extension providerとlifecycle。
- private artifact_binding/ArtifactBinding/artifact_version/source/artifactsをinstance所有として一般化しartifact既存契約を維持する。別の並行ownership indexを作らない。
- Rust/Node SDKと実作者例、minimal static form、served Vue実browser、隔離smoke、docs。public HTTP/WSへ任意process endpointを追加しない。

## インターフェース / データ構造
paramsは16KiB、TaskStatus replyはJSON escapingと追加fieldを含め32KiB、depth4/nodes128を上限にする。全てstrict snake_case、unknown field拒否、canonical nonnil UUID、pathは既存RelativePath制約（4096 UTF8 bytes/64要素、絶対/空要素/./../backslash/colon/NUL不可）。旧field alias無し。
- TaskTarget = {pane_id,instance_id}。実runはchannelのRunContext由来、入力owner/run/project/program/argv無し。
- `task.kinds(TaskTarget)` → `{kinds:[{kind,available}]}`。固定順 claude/codex/muse/agy/copilot。availableはサーバPATHで実行体発見のみ（依存/認証/モデル保証無し）。Linux providerと実AgentStart許可がある場合のみ5methodsをfeaturesへ追加。実binding/明示projectは呼出時にも検査する。
- `task.prepare({pane_id,instance_id,kind,task_file})` → TaskStatus。server発行task_idでrecordを予約し、所有IOでsnapshotを準備してreadyとなる。送信replyまでの期限5秒。超過ならpreparing状態と既知task_idを返し、statusで解決を読む。caller Dropはrecordを消さず、未startのreadyは期限で破棄する。prepare lost replyは起動無し。既知の同run/instance世代/kind/pathは同じ非terminal recordへ統合し、別kindの同pathはtask_conflict。terminal後の新prepareは利用者の新しい依頼であり、新ID。
- `task.start({task_id})` → TaskStatus。未知/期限切れIDはtask_not_foundで新規作成無し。readyのみqueuedへ一回transition、preparingはtask_not_ready、既にqueued以後は現statusを返す。startは待たず受付結果を返す。SDKはtransport IDとtask_idを混同せず、再送・retryを自動実行しない。
- `task.status({task_id})` → TaskStatus。現在実runと同じinstance世代／projectのreadのみ。新paneやprocessを作らない。unknown/別owner/current失効は同じtask_not_found。許可を持つ元ownerでも他runへ引継ぎ無し。
- `task.cancel({task_id})` → TaskStatus。preparing/ready/queued/creatingは取消intentを設定し、未commitの開始を止める。IO/保存が開始済みならsettleを所有する。committed以後はstateを変えずcancel_allowed=false。process停止は通常pane操作を使い、task cancelから既存paneへ入力/killしない。
- TaskStatus exact fields = `{task_id,kind,task_file,state,pane_id,run_id,error,save_effect,cleanup_incomplete,cancel_allowed}`。pane_id/run_id/errorは必須nullable。save_effect = none/replaced/unknown（実persistのTargetEffectへ対応、実enum名を実装前照合）。state = preparing/ready/queued/creating/committed/started/failed/cancelled/unknown。startedはPTY作成指示が成功した事実で、CLI認証・モデル処理開始/完了の保証ではない。errorは固定enumのみ（task_file_invalid/task_changed/task_unavailable/task_stale/task_cancelled/task_busy/task_save_failed/task_spawn_failed/task_internal/task_result_unknown）。戻り値に内部project path、body、executable path、PID、env、command全文は含めない。
- Statusのcreatingではpane_idが保存予定UUIDを示し、未決着のsave_effectはunknown。最終reportがnoneならpane_idはnull、replaced/unknownなら既知UUIDを保持する。committedのrun_idも起動intentの識別子であり、startedに至るまではprocess存在を断定しない。元app pane IDとは別。日時やLLM完了推定を追加しない。TTYの最終exit等は通常pane表示へ委ね、task状態をLLM完了に変換しない。

## 指示file / CLI / cwd
prepare予約後、bounded workerでproject rootをO_DIRECTORY/NOFOLLOW/CLOEXECでpinし、SelectedFileのproject identityを照合する。expected Stampの採取はmetadataのみで、dataはSelectedFileの全要素NOFOLLOW/read前後検査経由だけ。root選択時の明示symlink解決は既存Core同様canonical identityで固定する。64KiB超過/空file/invalid UTF8/NULを拒否し、snapshotとSHA256、root leaseをrecordへ保持する。Coreの1GiB上限をtask上限の代わりにしない。read後に変更されたpathをagentへ再読させず、snapshotを正とする。

初回promptは固定導入文（確認したファイルの内容を以下に示す、など）とsnapshotから作る。相対名はUI/TaskStatusで示し、CLIへpathの再読出しを依頼しない。promptの先頭がCLI optionにならない固定prefixを用い、shell文字列へ結合しない。claude/codex/museは `[prompt]`、agyは `[--prompt-interactive,prompt]`、copilotは `[-i,prompt]`。ユーザー入力による追加flag無し、approval bypass/headless flag無し。PATH解決はprepare時に行い、start時も同じkindの現在導入可否を確認する。選択済み実行体が交換されるOS同一利用者の権限まではsandboxしない。

directory FDは3以上/CLOEXECとし、initial SpawnSpec.cwdは `/proc/self/fd/N`。directory leaseは必ずactual spawn_blocking closureへmoveし、caller futureだけで保持しない。Core snapshotと同じdev/inodeであることを準備で確認する。start前のowned IOでもcurrent logical rootのidentityを確認し、後のpath置換でも初回processはpinしたprojectにしか入らない。processのcwdから外へのOSアクセスは禁止しない。

保存paneは通常terminal `{cwd:project,shell:/bin/sh}`。初回agent起動はtransient direct SpawnSpec、prompt/argv/FD pathを保存しない。復元は現在Hub同様未起動、通常Startではシェルを開く。初期agentを再実行するには明示の新prepareが必要。将来OSはこのLinux固定shellやproc pathのままavailableにしない。

## 保存 / 認可 / 所有
1. prepare時、実Authority AgentStart→Source同readのinstance世代→current app/view/key/明示projectを確認し、その世代をrecordへ記録する。kind/path duplicate reservationとbudget計上を同guard内で行う。IO/notify/lastFDdropはguard外。
2. startは同current guardでready→queuedを一度だけ確定し、容量予約済みtyped TaskJobをHubへ同期enqueueする。このtokenはmetadata/leaseだけを持ち、directory FDはdequeue後にrecordから外して実Hubの所有へ渡す。Secret/GUI grantは捏造せず、通常認証Jobとは型で分ける。
3. Hubが実行時に再認可し、pure planで元targetに隣接する同tabの背景paneをUUID生成する。focus/active workspace/tabを変更せず、表示領域不足やpane64件なら非破壊拒否。public Editに内部spawn knobsを追加しない。
4. 作成intentをrecordへ記録し、未起動のpaneだけを通常StateFilesへ保存/publicationする。通常apply_changeの先行launchは使わない。保存のactual effectをrecordへ記録し、保存不明やcleanup失敗ではspawnしない。creating中は未決着としてunknown effectを保持し、公開された新paneはSlot::newを登録し、以後失敗/取消でも削除しない。保存されたが公開に失敗した場合も既知の生成pane IDとsave_effectを保持し、通常fault処理へ接続する。
5. 保存完了後、Hubが最新documentから自分の追加後の対象を再解決し、元instance ownership世代不変、run/allow/target現在性、cancel intent、Clientsが稼働中であることを同guardで確認する。通常document revision変化（自分のpane追加）を失効の代用にしない。
6. 起動枠とLiveSessionなどの準備をguard外で終えた上で、guard内でcommittedへ一度だけtransitionし、所有するactivationへ渡す。実process IOはguard外。commit後の失効/呼出取消で受理済みjobを捨てたり自動retryしない。worker/Hubはactual spawn結果まで所有し、Handleと独立StateFiles leaseを通常slotへ接続する。spawn失敗は生成済みpane+failed、結果不明はunknown。committedを既にプロセスが実行された証拠として表示しない。
7. shutdownは新規受付を閉じ、未commitを取消し、queued/active IOと保存をsettleし、accepted activationとPTYを通常停止/reapへ接続してからStateFiles leaseを解放する。guard順Registry→Source→task state。外部IO/await/Source再publishはguard内禁止。最後のFD/buffer dropとnotifyはlock外。caller Dropは所有jobをabortしない。

## 上限 / 期限 / 異常系
- task records global64/run8（preparing/ready/active/terminalの合計）。予約失敗はtask_busy、既存recordを追い出して新規startを通さない。非terminal duplicateは同じslotを再利用。
- 準備IO active2/queue8、1file64KiB、snapshot合計最大64×64KiB（4MiB、prompt導入文別途最大2KiB/record）。readyのdirectory FDは最大64、実IO中のCore FDはactive分。task leaseの期限15分。各recordの有限expiresを作成時に固定し、statusで延長しない。未commit期限はcancel、terminalは期限で削除、committed jobは完了するまで所有しexpiryを理由にdetachしない。
- start Hub queueは既存32枠と共有、process spawn並行は既存2枠。enqueue失敗時はreadyを維持し、確定前にtask_busy。startの受付→実起動準備の上限15秒（長いsyscallはowned settleを継続し、期限後は未commitを起動しない）。OS spawnにdeadlineで成功/失敗を捏造しない。spawn worker panicの未知結果はruntime終了までnamespace leaseを保持して再利用を防ぐ。
- fileIO caller deadline5秒、actual syscall中もactive枠とleaseを保持しshutdownはjoinする。無限thread増加を避ける。CLI PATH上限64要素、path総長64KiB、1候補4096B、5種類。探索をGUI/request threadの同期IOで行わない。kindsは同じIO枠を使い、上限超過はtask_unavailable。
- エラー診断は固定code/message、prompt/spec/env/資格情報/実file内容をDebug/traceに出さない。argvは同一OS利用者に見え得る。状態lost/期限切れは再start/newprepareを自動実行せず不明として表示する。

## UI / SDK
作者例は既存static display formとcurrent display/versionを使い、種類select、相対指示file input、準備、確認したkind/path/サーバの新作業pane、開始、準備の取消、状態確認をlabelで識別する。prepare後は確認段階、開始は一回、送信中はdisable。取消は未commit intent、commit後は起動を取り消したと表示しない。取消要求済みの依頼はcached Readyでも開始を抑止し、手動statusで確認する。statusがReadyなら開始抑止を維持したまま取消の明示再要求を許す。自動poll無し、明示状態確認のみ。手動確認も同時1件。

native select/input/buttonのTab/Enter/Spaceを用いる。段階切替でautofocusせず、取消は同面の入力へ戻す。閉じても受付済みの仕事は消えず、既知ID/結果はextension側に保持する。新frame/旧versionへの遅いreplyは既存display guardとローカルgenerationで抑制し、別focusを奪わない。startのlost replyは同ID statusへ誘導し、再prepare/startを自動実行しない。instanceが失効してstatus不可なら不明とし、存在するpaneを削除しない。

Rust/Node SDKは同strict DTOとbounded reply codec、5methodsとcancel/statusの型、CallOptionsを提供し、自動retry無し。例は実provider上のmain/viewを実際に解決し、未知kind/実行場所のfallback無し。既存PTYへのkey/wheel/paste遮断と退出は既存FrameHost/FocusLeaseを使う。

## 受け入れ基準との対応
- AC1: 実ControllerのRust/Node拡張と同session GUI設定を入力に、AgentStart有無/current main/view/偽run/別owner/未binding/project無しのkinds/prepare/start/statusを実providerで検証する。
- AC2: 隔離projectの実file/rename/symlink/FIFO/size/invalidUTF8/NULを入力に、Core snapshot/identity/pinned cwdとowned IOの回収を検証する。起動CLI fixtureで実argvの内容を照合する。
- AC3: barrierで遅らせた実prepare/Hub保存/commitの間にrun停止、宣言削除、target/project/allowの往復、cancel/shutdownを入力し、未commitの未承認起動無しと保存/実process所有を確認する。
- AC4: 同じprepare/start/status、異なるkind、reply loss、期限を入力し、ID既知startのみ・未知からrecord生成無し・二重process無し・生成paneとunknownの区別を検証する。
- AC5: private PATHの5kind fixtureと欠落/非実行体、実PTY cwd/args、保存失敗・不明・restart、queue/counter/deadlineを入力に、上限と回収、診断の秘密非露出を検証する。
- AC6: 実Rust/Node作者例、実server/PTY、served VueのUI入力を接続し、prepare→確認→start→statusの結果と通常PTY不変を検証する。有料モデルは使わない。
- AC7: 各重要保護の一箇所変異と実named failure/exact復元、committed外部target恒久smoke、独立taskcheck/cross/fresh finalを証跡へ残す。上位T7と他OS/性能未完了を維持する。
- AC-I1: served作者例を開閉する入力から、labelと状態、既知task ID維持／受付後の非取消を確認する。
- AC-I2: 種類/pathの準備、取消、確認後開始、lost replyとstatus入力で、未確定の非実行と既知ID追跡を確認する。
- AC-I3: 実browserのTab/Enter/Spaceと退出キーを入力し、native form操作と本体復帰を確認する。
- AC-I4: 別tab/focus変更と旧frameへの遅い結果を入力し、背景paneの追加と表示更新がfocusを奪わないことを確認する。
- AC-I5: author面でkey/wheel/paste、通常PTYで通常inputを入力し、前者の漏れ無しと後者の動作、既存app/view/displayの回帰を確認する。
