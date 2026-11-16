# 調査: 現在拡張パッケージの有限形式と作成IO

## 調査の問い
- Q1: 配布物から現在Entryへ結線するために何を保持し、何を導入先で決める必要があるか。
- Q2: 大きいnativeバイナリと厳密JSON/有限メモリを、通信の上限を変えずに扱えるか。
- Q3: source内限定の読取と既存出力を壊さない公開・中断/期限の所有に既存APIを使えるか。
- Q4: CLI/検証/文書の配置と、後続installへ残す境界はどこか。

## 判明した事実
- F1: 現在registrationは`schema_version:1`、Entryはid/execution/description/enabled/allow/main_view/views/on_unresponsive/cwd。serdeのdeny_unknown_fieldsとnative JSONのduplicate/depth/node検証が先に働く。execution Native.program / Javascript.scriptと任意node、cwdは絶対パスを要求し、projectのcwd指定は拒否する。Entry::from_value/parseが公開されている（crates/extension-host/src/registration/mod.rs: Execution::validate/path/Entry::finish/Entry::from_value、registration/wire.rs: EntryData）。manifestの相対実行先をEntryへそのまま渡すことはできない。
- F2: Allowはscript-html/agent-start/desktop-agent、MainView/追加Viewは公開型でplacements/targets/terminal等を持つ。Entry::finishが文字・重複・個数を検証し、allowを正規化する（registration/mod.rs: Allow/MainView/View/Entry::finish）。この現在型を再利用して表示/権限を検証できる。登録のenabled既定はtrueなので、導入向けに無効を保証するには明示falseが必要（registration/wire.rs: enabled）。
- F3: 厳密JSONのDEFAULT_INPUT4MiB、MAX_INPUT/OUTPUT各8MiB、max_depth64/max_nodes65536がハード上限。小さいLimitsを指定でき、UTF8/duplicate/標準Numberを検査する（crates/protocol/src/json.rs: constants/Limits::validate/parse/encode）。native SDKのために既定を変えず8MiB最大だけ増やした履歴があり、32MiB級の配布物を丸ごとJSONへ入れるなら現状のAPI上限を超える。これは配布形式設計の制約で、通信上限を増やす根拠にはならない。
- F4: 固定参照の旧packageはJSON+Base64とNode `.mjs`を対象にし、最大bundle32MiB/file8MiB/files128、SHA-256、無効導入と別有効化、removeはファイル保持、user/projectの区分という利用機能がある（read-only `/workspaces/sodashitsu-main-live-assistant-agents/docs/plugin-packages.md`「作る・配る・導入する」「マニフェスト」「ユーザー導入とPJ導入」、同packages/client-core/src/node/pluginPackage.ts: PluginManifest/PluginBundle/MAX_BUNDLE/MAX_FILE）。これは機能在庫だけであり、旧wire/reader/byte一致を新形式の制約にしない。旧assistantCharacters等の表示素材は後続desktop領域で扱い、本workの既存View契約へ無理に混ぜない。
- F5: BoundedFile::open_atはliteral basenameだけを受け、O_NOFOLLOW/O_NONBLOCK/CLOEXECで開いて同一FDからfstatとbounded readを行う。ReadPolicyでregular/owner/mode/長さを検証し、read_stableはread前後のmetadata一致を確認する。8KiBごとにContext::ensure_liveを呼ぶ。read_stable自体は後の外部renameまで固定するものではない（crates/persist/src/file.rs: basename/BoundedFile/open_at/read_stable/read_bounded）。
- F6: ParentDir::openはcanonical pathを開きcurrent uid・group/world非書込を要求してdescriptor identityを固定し、verify_currentがlogical/canonical/identity/権限を再照合する。open_childはliteral子をO_DIRECTORY/NOFOLLOWで開き、親/子を再照合する。root openはcanonicalizeするため、source根のsymlink自体も拒否する場合は先のsymlink_metadataとidentity照合が必要（persist/src/file.rs: ParentDir::open/open_child/child_inner/verify_current）。明示出力の親にも同じ権限条件が適用され、共用書込/tmp直下は適切な出力先ではない。
- F7: PreparedWriteはprivate stagingを作り64KiB単位で書き、contextとparent/temporaryを照合する。commit_with_checkのCreateOnlyはGNU Linux renameat2(RENAME_NOREPLACE)で公開し、既存targetの種類に関わらず置換せずConditionChangedへ戻す。成功はeffect Replaced、cleanup失敗は別情報。fsync durabilityは提供しない（persist/src/atomic.rs: module doc/Temporary/PreparedWrite::prepare/commit_with_check、persist/src/error.rs: TargetEffect/Error）。新規配布物の公開へ使え、既存出力を読み直して上書きする処理は不要。
- F8: OperationPoolは有界Semaphoreを確保しTokio spawn_blockingでContext/IO資源を保持する。drop/cancel/timeoutはCancellationへ入り、実worker終端でResources drop→settlementへ進む。開始済みcommitはPendingWriteで追跡し、未完了を成功にしない。CLIの既存CA file読取もOutcome別にPendingWrite::wait/Cancellation::settledを待っている（persist/src/operation.rs: OperationPool::start_inner/Resources/Operation::wait/PendingWrite::wait/Cancellation::settled、crates/sodactl/src/client.rs: certificates）。CLI自身がprocessを強制終了された後のcleanupは保証できず、単純な観測timeoutで実IO終端を主張できない。
- F9: CLIはcrates/sodactl/src/main.rsのrunがサーバ認証操作をclientへ分岐し、debug frame/line diagnosticsを別処理にしている。FailureはJSON stderr/name/message/exit code、stdoutは結果JSON。現在plugin分岐はない。Tokioはrt/net/timeのみでsignalは未有効（crates/sodactl/Cargo.toml/main.rs/client.rs）。新しいローカルpackage操作をclient資格情報/URL無しで独立moduleへ追加できる。
- F10: SHA-256はsha2=0.11.1を既に使用し、Digest/Sha256::digest/new/update/finalizeが現在trustで使われている。serde/serde_json/persist/protocol/registrationもworkspace内にある（extension-host/Cargo.toml/trust/mod.rs、Cargo.toml）。release Rust observerは本環境で約1.37MB（root/committed外部targetの実file stat）、Node実例はpackages/extension-sdk/examples/observer.mjs。現在SDK実例をfile8MiB以内の実配布データとして使える。全体性能/他OS受入を意味しない。

## 影響範囲
新packageのpure schema/codecとopt-in IO、CLI分岐/依存、unit/実IO/実CLI・smoke/docsが主。現在host/SDK/WS/登録保存やVue sourceへのproduct変更は不要と見込む。登録へ値を渡す契約テストはEntry::from_valueで検証するが、本workはextensions.json/承認/起動を変更しない。

## 実現性 / リスク
小さい厳密JSON headerと有限のraw file payloadを分離すれば、既存JSON/通信の8MiB制限を変更せず大きいbinaryを収容できる。この形式の具体化はdesignで行う。単一Vec/借用sliceの所有とencode時の二重保持は予算に含め、payload hash/件数/総量のchecked演算・深いpathを制限する必要がある。hashは作者/コード安全の証明ではない。複数source fileの個々のstable readは全sourceの同時snapshotを保証しない。出力の新規原子公開と源泉の検査を区別する。

## 実装アンカー
- A1: registration/mod.rs Execution/Allow/MainView/View/Entry::from_valueとregistration/wire.rs — 現在値とscopeの唯一の検証元。公開型を再利用し、後続導入時のroot/targetへbindする契約を検証する。
- A2: protocol/src/json.rs Limits/parse/encode、extension-host/src/trust/mod.rs Sha256 — headerの厳密/有限JSONとhashの既存API。
- A3: persist/src/file.rs ParentDir/BoundedFile/ReadPolicy、atomic.rs PreparedWrite/CommitMode::CreateOnly — basenameごとのdescriptorに固定したsource読取と新規出力公開。
- A4: persist/src/operation.rs OperationPool/Operation/Outcome/Cancellation/PendingWrite、error.rs Error/TargetEffect — 中断/期限/commit/cleanup所有。CLI既存client.rs certificatesが待機分岐の例。
- A5: crates/sodactl/src/main.rs run/USAGE/Failure、Cargo.toml、tests/cli.rs、scripts/smoke/.aidev/config.yml — plugin pack/inspectローカル入口と恒久smoke。新実装crate/ファイル構造はdesignで特定する。
- A6: packages/extension-sdk/examples/observer.mjs、crates/extension-sdk/examples/observer.rs、docs/extensions-registration.md/docs/extension-sdk.md/docs/node-extension-sdk.md — 実payload/作者手順/現在契約。

## 実装時の注意
元repo/固定参照はread-only、全試験はprivate Temp。共用/tmp直下や他人のtreeをsource/outputにしない。ParentDir root canonicalizeと子NOFOLLOWの差、stable file readと全tree snapshotの差を隠さない。新規出力はCreateOnly、上書き/force不要。current Entryへbindしても承認/導入/実行許可ではない。旧bundle reader/同梱Node/自動npm install/hooksは追加しない。cargo fmt --allを使わず、untracked vendor targetを触らない。

## designへの申し送り
manifestのportable execution/native target/現在権限とView、binary header/payloadの上限と整合性、CLI出力/失敗/中断待機、pureとIOの依存境界を定める。install/登録台帳/有効化/ファイル削除は次workのまま。root/deadline/commit所有は既存persistを再利用し、新private unsafe/独自lockを増やさない。数十file未満のslice見積をtasks前に確定する。

- T3実装時の追加照合: bundle::hashのcrate内共有へ変更してpack完了digestを再利用し、payloadの再parse/全file再hashを避ける（T3対象へbundle.rsのvisibilityのみ追加）。またTokio1.54.1実installed source `.../tokio-1.54.1/src/time/clock.rs` のpause/Preventing auto-advance節をrootが直読。spawn_blocking中はclock自動進行が抑止されるため、private gate保持中のready未成立は単回pollで観測する。追加探索2、coding累計unplanned_lookups2。

- T4追加照合: rootがexact installed Tokio1.54.1 `src/signal/unix.rs` Signal/ signal/recvを直読。signal()はruntime/reactor中に登録して失敗を返し、recvは通知を受ける。最初の登録後のOS handlerはprocess寿命へ残り、Signal receiver dropで既定のOS動作は復元しない。plugin一命令のプロセス内だけで登録し、他のCLI命令はそのmoduleを実行しない。追加探索1、coding累計unplanned_lookups3。
