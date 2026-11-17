# 調査: current PJの規約/スキルinspection

## 調査の問い
- Q1: 実際の規約・skill形式/探索場所は何か。候補発見とCLIでの有効化を区別できるか。
- Q2: PJと異なるuser/admin/plugin rootの読取で、許可境界とsymlinkの扱いをどう固定するか。
- Q3: 既存RustのCallerGrant/Source/PJ scope/Context IO/ファイル読取をどこまで再利用できるか。
- Q4: YAML metadataを有界かつコード実行なしで読めるか。型/duplicate/alias/tag/深さの落とし穴は何か。
- Q5: 最小UIの操作・focus/取消・late採用・PTY境界と実装アンカーはどこか。

## 判明した事実
### F1: Agent Skillsの標準形式と段階読込
[標準](https://agentskills.io/specification)はSKILL.mdのYAML headerとMarkdown本文、必須name/description、補助資料の相対参照を定義する。nameは64文字、descriptionは1024文字まで。標準の名前制約と、各CLIが実際に受理する形式は同一とは限らない。[実装者向け文書](https://agentskills.io/client-implementation/adding-skills-support)は一覧metadata→選択本文→必要な資料という段階読込を示し、探索先/衝突/部分結果の方針は実装が定める。後者は不正YAMLの修復や名前制約の緩和も提案するが、これは標準文法とは別の推奨である。今回、黙った修復を必要条件にはしない。

### F2: CLIの探索/有効化とmetadataは別
[Codex公式](https://learn.chatgpt.com/docs/build-skills)はrepositoryの.agents/skills、user/admin/systemとsymlink、同名候補の併存を説明する。[Claude公式](https://code.claude.com/docs/en/skills)には.claude/skillsの各scope、name/description省略時の扱い、client固有のfrontmatter/実行時展開がある。したがって単に見つけたファイルを「CLIで起動可能/有効」と表示する根拠にはならない。Sodashitsuはreadonly候補と出所を返し、実行・session設定の再現をこの機能へ混ぜない。この点は両者の差からの設計上の推論。

### F3: 規約はCLIごとの優先と設定がある
[Codex AGENTS](https://learn.chatgpt.com/docs/agent-configuration/agents-md)はoverride/AGENTS・project階層・総量制限を説明する。[Claude memory](https://code.claude.com/docs/en/memory)はCLAUDE系/AGENTSの選択が設定でも変わると説明する。今回のサービスはCLIの全設定を読む機能ではないため、対応する固定規約ファイルの候補・出所を示し、実CLIが自動適用したという断定はしない。import/command展開も本文のデータとして残す。

### F4: Node側は機能調査資料であり、wireの正典ではない
固定参照176b20258b2082fa92b70abebc07e08e3023caefの`packages/server/src/work/WorkContext.ts::scope/inspect/skill`はPJ実体の検査、規約、一覧からのskill本文を担当する。`work/skills.ts::discoverSkills`は親/.git境界、project/user/plugin等を探索し、regexでfrontmatterを読む。`extensions/TaskAgentLauncher.ts::startOperator`と`work/WorkAgentRequests.ts::create`はwork.inspect/scopeへ依存する。`work/WorkAgentLauncher.ts::launch`と`docs/remote-work.md`に後続の実操作元実行がある。これらは読取専用で確認し、Nodeの旧API/metadata quirks/例外握り潰し/一般login tokenをRustへ移植する条件にはしていない。

### F5: 実callerとPJ-only epochは既にある
`runtime/caller.rs:9`のCallerGrantは実AuthService/Clientsを参照し、checkで現在のsessionを検査する。`panes/source.rs:93`のworkspace_versionはdocとPJ epochを同じreadで返す。`files/scope.rs:22,44,79`はSource→recordsの順にactual caller・PJ/epoch・owner/expiryを照合する。IO/await/通知/大きな値の最終dropをguard内へ持ち込む根拠にはならない。

### F6: 公開file readをcatalogueへ流用するとquota/書込ticketが混ざる
`runtime/files/mod.rs:338-374`のProduced::Read処理はtext返却に加えてDocumentを登録する。上限は`workspace-files/src/limits.rs`の128global/32session。大量のSKILL metadataへ公開readを順次呼ぶと、この枠を使い、不要な書込可能文書を作る。`workspace-files/src/fs.rs:100`のCore readはticket/textを返すだけなので、public document登録をしない内部readonly操作としての再利用が候補になる。

### F7: FSの安全なprimitiveと制約
`persist/src/file/directory.rs:40`はconfigured rootをcanonicalizeしてidentityを固定し、`file.rs:367`のopen_childは相対子を検査する。`workspace-files/src/fs.rs:46,62,100`のproject/parents/readはroot identity/chain・singlelink・stable bytes/hashを検査する。`ticket.rs`のProjectSpec/ReadTicketは非Deserializeで、ticketにtext/FDはない。configured root自身のsymlinkと、相対資料/skill子のsymlinkを一律に扱ってよいという意味ではない。既存Coreは相対子のsymlinkを拒否するため、別root/別skillへのリンクを扱うなら明示の許可rootと再検査が必要になる。

### F8: metadata parserの選択肢と実probe
[yaml-rust2 0.13.0](https://docs.rs/yaml-rust2/0.13.0/yaml_rust2/)はYAML/イベントAPIを公開する。上限/duplicate/field型を自前AST処理に足す余地があるが、その実装はまだprobeしていない。一方[serde-saphyr 2.1.1](https://docs.rs/serde-saphyr/2.1.1/serde_saphyr/)にはdeserializeのみのfeature選択と、duplicate/tag/budgetの設定がある。実際にdownloadしたCargo.tomlはMIT OR Apache-2.0/MSRV1.89、productのMSRV1.100で隔離probeをcompileできた。product依存/lockfileは未変更。

`probes/yaml-Cargo.toml/yaml-Cargo.lock/yaml-main.rs`は再現用。実行元はprivate `/tmp/soda-work-inspection-yaml-dy4i2la3`、HOME/targetも同所、CARGO_HOME/RUSTUP_HOMEだけ既存toolcache。実state/資格情報/実HOME資料は読まない。initial.logではtyped Stringが数値を文字列化する反例を観測した。strict-final.logはno_schema=true等で、duplicate/alias/tag/sequence/numeric/bool/ignored-field anchor/null/multidocを拒否し、folded scalarとignored-fieldの深さ制限もassertしてexit0。これはresearch probeで、product受入test数へ加算しない。

### F9: Parser既定だけでは資源/診断の要件を満たさない
[Budget](https://docs.rs/serde-saphyr/2.1.1/serde_saphyr/budget/struct.Budget.html)の既定はmetadata用途に比べ大きい。入力byteとdepth/nodes/events/scalar/anchor/alias/mergeを明示する必要がある。[Options](https://docs.rs/serde-saphyr/2.1.1/serde_saphyr/options/struct.Options.html)にはStringの型推論、snippet、tag等の設定がある。from_strの入力byteは呼出側でも制限する。OptionsはSend/Syncではないので、blocking側で生成する候補になる。外部include/properties/robotics等は本件の機能ではなく有効化する理由がない。library errorの自由文/snippetをAPIやログへ出さない。

### F10: 有限IO/終了所有の既存アンカー
`persist/src/operation.rs:299,327`のOperationPool/startとContextは実blocking closureの所有を持つ。`runtime/files/owner.rs`と`runtime/files/write.rs`にはaccepted job/StateFiles lease/actual settlementのパターンがある。`runtime/mod.rs:192`の必須manager初期化、`runtime/transport.rs:179`のshutdown待機へ新providerも結線が必要。待ち手timeoutだけでIO/leaseが解放されたと見なさない。

### F11: UI規範と現行の実証済みpattern
[WAI APG modal](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)は内部focus/Tab循環/Escape/現在の起点への復帰を示す。[HTML dialog](https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element)はshowModal/cancelとinertの基盤となる。native dialog＋label/select/button/list＋readonly本文なら独自tree/listboxの複合keyboardを作る必要がない。`WorkspaceFiles.vue:18-47`と`App.vue::managementOpen/syncFiles`にはcurrent generation/IME/focus/PTY隔離があり、実HTTP待機でfocused buttonをdisabledにするとfocusが外れることを前familyの実browserで確認した。readonly表示でもaria-disabledの開始guardや遅い結果の非奪取が必要。

## 影響範囲
新readonlyinspection Core/strict DTO、serverのactual認証・PJ/Source/IO/小さいcatalogue保持とHTTP/startstop、Client/inspection owner/native modal/App、privatefixture/恒久smoke/docs。既存file書込/拡張/実TTYの意味を広げない。CLI/desktop/operatorへの能力告知はまだ追加しない。

## 実装アンカー（変更前snapshot）
- A1: `crates/workspace-files/src/{fs,ticket,limits}.rs` project/read/listとopaque metadata — 内部readonly再利用候補。write文書登録とは別。
- A2: `crates/persist/src/{file,operation}.rs` と `file/directory.rs` — pinned root/child/metadata/names/stable read/Context/OperationPool。
- A3: `crates/server/src/runtime/{caller,files/scope,files/mod,files/owner}.rs` と `panes/source.rs::workspace_version/with_current` — actual caller/current PJ/owner/expiry、document quotaに混ぜない境界。
- A4: `crates/server/src/runtime/{mod,transport,http/files}.rs` — mandatory Shared/startup/stop、same-session preflight/body budget/fixed errorの既存導線。
- A5: `web/src/{files,file-client,file-operations,client}.ts` — strict parser/有界HTTP/epoch/one owned read/実hashの候補。公開APIをNode wireへfallbackしない。
- A6: `web/src/components/WorkspaceFiles.vue` / `App.vue` / `web/tests/{harness,files-harness,files-family.spec}.ts` — native modal/生publication/input境界/private環境と実browser観測。
- A7: 新inspection用schema/Core/owner/componentと各test/smoke/docs — new fileの置き場はarchitectureで確定。型/名前/limitの最終値はまだdesign未決定。

## 実装時の注意
- 02-runtime補足（Core承認後の直接読解）: `auth/state.rs::verify_session` は有効検査でlast_seen/live追跡を更新する。idle record cleanupでこれを呼ぶとsessionを延命するため、cleanup専用の非更新owner照合が必要。`runtime/lifecycle.rs::Clients::revocations/subscribe` は通知を持つが失効owner一覧は返さない。新しい照合helperは権限にならず、全IO入口/採用は従来のactual CallerGrant/同runtime/PJ binding検査を通す。
- 02-runtimeの実接続アンカー: `runtime/mod.rs::Server::start/Shared`、`transport.rs::run` のcleanup、`http.rs::admit/router` のpreflight/body/sanitize。`runtime/files/tests.rs::Fixture` はactual AuthService/Source/StateFilesを持つためbridge試験へ局所再利用できる。`http/files/tests.rs` はactual server private stateとcookie取得の例だが、work試験はprivate configured rootsを注入し実HOMEを走査しない。
- Root/frozen/稼働環境は不変更。global rootsは実HOMEから自動probeせずfixture環境を明示する。skill metadataの中身を実行しない。
- user/global資料を読んでも、最後にcurrent PJの物理identityを再検査する必要がある。Source文字列/epochだけではPJ directoryの置換を検出できない。これはF5/F7からの結合上の推論。
- Code上の型/既定に依存しすぎない。YAML numeric→Stringの反例、read DTO作成でwrite quotaを消費する反例はprobe/一次codeで確認した。
- rootが一次照合を担当し、独立contextは文書/差分の内部点検だけ。変異中の別edit/build/review無し、actual compile/named FAILED/exact復元、task local commitを維持する。

## designへの申し送り（方針候補であり現状の事実ではない）
- CLIの全設定/暗黙実行を再現せず、nativeの対応sources・規約候補・metadata候補と出所を明示する。CLIで実際に有効/起動可能というflagを作らない。現在CLIの通常optional metadataの扱いと、無効YAMLの修復/旧wire互換は区別する。
- source roots/祖先探索/実体pin/alias許可・拒否、同名併存とdedupe・native優先/部分結果、規約の順序と内容versionをdesignで固定する。任意path/深いplugin-cache全走査をcallerへ開かない。
- 公開file readを繰り返す案はquota/書込ticket混在のため避ける。Core/persistのreadonly処理とactualCaller/PJ bindingを狭い内部境界で再利用する案を優先し、汎用FS/権限基盤の大規模な作り直しは避ける。
- catalogueは有限metadata/ticketだけを保持し、本文/FDを長期保持しない。資料の読取前後にSKILL.md/source version/current PJを再検査する。IO/parseとSource/records guardを分け、期限/取消/stopを実settlementへ結ぶ。
- parserは上記隔離probeのbudget/typed APIを出発点にできる。名称/descriptionの通常省略/validationはengine差を踏まえてdesignで明示し、JS regexや自由な文字列修復を足さない。
- UIは既存native modalの知見を使い、選択したorigin/versionを明示する。古いscopeを現在へ再束縛せず、失敗は明示更新へ。大規模ならCore/actual runtime/Vueの単層分割を検討する。
