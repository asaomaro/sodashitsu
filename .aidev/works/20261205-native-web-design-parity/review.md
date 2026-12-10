# 点検記録

- requirements R1: 内部整合CHECK ok/FINDINGS0、approve済み。
- design R1: must1。未コミット差分の対象が、除外した稼働TSと保全中のRust T2で曖昧との指摘。report1後、前者/後者を本文に明記。内容自体は別repoだが、実装者の誤読を避ける修正を採用。R2はこの修正と影響だけを確認する。

- design R2: 修正と影響のみCHECK ok/FINDINGS0、CLIreport0/approve。coverage design12/12。
- architecture R1: 内部整合CHECK ok/FINDINGS0、CLIreport0/approve。接続・画面・受領済み操作の寿命とnative描画/既存hostの境界を確認。

- tasks R1: CHECK ok/FINDINGS0、CLIreport0/approve。最初の返却形式はPASS/文字列findingsだったため、内容を変えずok/0に正規化して再返却を受けた。coverage strictは12/12・7task・gap0。T1は20利用単位の監査、340単体、source build、隔離browser起動証拠と限界が揃ったためrootがチェック。文書のみなので個別taskcheckは規約どおりcrossへ。候補採否はpendingと明記、後続を止めない。

## T2 metadataのコンパイル前静的点検
別contextでAPI/型/認証/fixture/defaultを点検。実害の指摘0。「Axum GETはHEADも受けるのでGET専用を厳密に求めるなら拒否が必要」という条件付き指摘は、通常HTTPのHEADも同じ認証を通り本文が出ず、今回GET以外のHEAD禁止は要件でないため採用しない。新たなメソッド制限基盤は追加しない。rootは実コードを読んでactor拒否/cookie検証/no-store、固定procのbounded読取、実LiveConfig.scrollbackを確認。正式T2全体taskcheckは未実施。

## T2 R1 タスク点検ログ
- [must][conv:-] ViewSync.ts:101の重複判定に選択paneがなく、同tabの分割paneを選択してもnative Client.activeが更新されず入力を拒否する / 対応: 修正依頼中。
- [must][conv:-] native-connection.ts:28は未paintの可視非選択paneをresizeせず、その後publishPaneだけでは寸法を再適用しない / 対応: 修正依頼中。
返却のタグ表記だけ同一2件を[conv:-]へ訂正して受領、CLIreport2。2paneの実browser操作を対象検証に追加する。

## T2 R2 タスク点検ログ
- [must][conv:-] native-composition.ts:36は前回frameの有無で初回を判定するため、同connection/runで非表示から再表示した非選択paneの後着描画でresizeを再適用しない / 対応: 修正依頼中。
R1のfocus更新は実browser負対照と修正後PASSで確認。R2 report1。maxTaskCheckRounds=2を維持し追加taskcheckを行わず、この修正と限定回帰を記録して後続のfresh finalで点検する。

## T3 terminal-launch コンパイル前の限定静的点検
別contextでcookie/connectiongrant/run/所属・bounded観測・fallback・spawn/save取消の内部整合を点検。単一Hub jobの直列性を確認し、観測中の通常pane移動との競合という仮説は撤回。実害確認した指摘なし（未実行・未コンパイルであり正式T3taskcheckではない）。rootは実コードでFile openではなくmetadata+faccessatによるdirectory検証、同run再照合、spawn後fallbackなし、既存create/apply経路を確認。

## T8 R1 タスク点検ログ
- [must][conv:-] WorkspaceView.vue:201は進行中write中もreadがgenerationを進め、先に旧内容を表示した後の保存成功を破棄できる / 対応: 保存所有中の再読込競合を限定回帰で確認し修正中。CLIreport1。

## T3共有設定のコンパイル前点検
保存worker/DTOの別context静的点検は実害確認指摘0。正式T3taskcheckではない。rootは通常cookieとbridge:falseなlocal-terminal leaseの違いを確認し、新しいverify_normal_sessionをHTTP wrapperとpreferences WS入口に使用した。workerのdrain終了をtransportのclients.drained後へ接続し、受領済み保存をcaller取消だけで失わない。実binary/WS検証は継続中。

## T8 R2 タスク点検ログ
保存所有中の再読込を止める差分と影響を再点検しCHECK ok/FINDINGS0、CLIreport0。既存read同士の最新世代優先は維持。rootが指摘前失敗と修正後8件PASSを確認。

## T3 items コンパイル前の限定静的点検
- branch未観測nullのshould1件: items契約で未観測nullを許可する段階で、branch表示の完全受入は後続に残す。観測値を捏造しない。
- cache分離差分must1件: strict directoryが異なる際にlegacy identity/rankを消す / 対応: strict_directoryを独立保持し、strict成功・失敗双方でlegacy cache/rankを保持する回帰を追加。root差分読解＋対象単体で検証、fresh finalへ独立修正確認を継承。正式T3taskcheckは対象一式の後。

T3途中root点検: 新認証の受理前待機を有界化、HTTP設定の余分field拒否、worktreeの共通HTTPsanitize登録とOrigin拒否の分類を修正し、限定正負/実HTTPで確認。これは正式taskcheck/cross/fresh finalの代用ではない。T2 R2とstrict graph cache修正のfresh final継承は維持する。

## T3 R1 タスク点検ログ
- [must] popupの開始待ちcloseがHub enqueueより先行した場合、遅い起動成功のabandoned分岐でclose再送がなく残存する / 対応: frontendの同launch・同接続での遅成功close再送と回帰を準備中。root発見を独立点検で確認。 [conv:-]
- [should] メニュー/Ctrl+Shift+Vの非同期clipboard読取前に入力FIFOへ予約せず、後続Enterがpasteより先行する / 対応: 現行Client FIFOへの読取り前予約を準備中。 [conv:-]

## T3 R2 タスク点検ログ
R1の2件は修正と同じ回帰のPASSで確認。rootはblur listenerを転送完了時に除去（scope abortで後続入力を捨てない）するcleanupを追加。
- [should] 手動pasteが画像ショートカット用2秒読取期限を継承し、clipboard許可待ちが長い場合に失われる / 対応: 手動読取のみ許可待ちを維持する限定修正を準備。max2roundを維持し修正差分の独立再確認はfresh finalへ継承。 [conv:-]

R2修正済み: manualpasteだけ許可待ちを維持し、shortcutの期限を保持。2150msの修正前失敗と修正後PASS、型/build・関連unitを確認。独立修正再確認はD23どおりfresh finalへ継承。

## T5 タスク点検ログ
- 初報の限定点検0件をCLIへ先に記録したが、実読証跡から未点検範囲が残ると判断し、rootは完了を認めず追加点検を要求した。補足の正式結果は以下1件。CLIは既報の上書きを認めないため2回目のstart/reportで実件数1を記録した。sourceは両点検中固定、2round上限を維持し、修正差分の独立再確認はfresh finalへ継承する。初報0をT5全域の合格と扱わない。
- [must] 保存中の表示非表示で世代が変わり、`WorkspaceView.vue`のfinallyがUIのbusyを解除せず再表示後の保存・再読込が無効になる / 対応: UI要求の所有と値の適用可否を分ける限定修正と同fixtureの修正前失敗/修正後成功を確認済み（D85）。FileOperationsの受領済み結果・draft保持・権限失効は維持する。 [conv:-]
- 点検対象: grid共有購読/失効、app/extensionのgrant・保存receipt、packageのdigest、子mount/リンクのDOM所有、workspace editorのdraft/保存結果。一次TS比較はroot、独立contextは内部の正確性と規約を点検した。検証証拠と全ACの独立最終reviewはwork終端で行う。

## T6 D97 desktop候補の適用前・限定境界点検

別Terra contextでpolicy/CAS、source/inputの失効、helper所有、muxの物理出力、browser paint ownerを点検。正式T6全体taskcheck・cross・最終reviewの代替ではなく、全経路の完成判定はしていない。

- [should][conv:-] `desktop_share/settings.rs`: 実ファイルCAS不一致を検出してもcached許可が有効なままで、新規共有開始と管理者のreadback/CAS回復が誤る / 対応: 実不一致だけ安全に現在ファイルを読み直し、disabledを適用、不正/失敗は利用不可へ。通常の古いclient revisionや権限拒否で現sourceを退役しない。修正差分の独立再点検で追加具体指摘なし。
- [should][conv:-] 候補throughput v1 `desktop_share/worker.rs`: 毎turnのSent追加でstdout読取が阻害され、連続入力中のACKと映像が滞留する / 対応: v1は未適用、旧batch flush後・command前のread機会を固定したv2を適用。同修正だけ独立再点検し追加具体指摘なし。既存capacity8 channelとFramerの24ACK順序、通常入力/priorityのread機会を対象テストで確認。

rootの一次照合で見つけたHTTP取消後の受領済み保存lease所有、pending enableを解除する状態遷移、終了時await前の同期失効、frame重複JSON解析と10ms/8KiB待機も適用前に修正し、影響差分を別contextへ照会した。実OS source/permission/input/drain、全プロトコル/配布の点検済みという意味ではない。

## D98 Web接続差分の限定再点検

source queryのstrict decoderとwatch/run/connection/workspaceのcurrent照合、phase.publish後の実Docの同期選択、後続refreshが既存の有効な選択を保持することを別Terra contextが確認。修正差分に追加の具体指摘なし。元の静的点検を全体review済みへ読み替えず、正式T6/task間/fresh finalは未了を維持する。

## D117 限定点検（正式T4全体点検の前）

- RPC/物理group・既存client、fork専用composer/Reply/pin/初回・継続入力、origin/resume補完をそれぞれ別contextで点検し、実装上のmust/shouldは0。これらは正式T4全体taskcheck/cross/fresh finalを代替しない。
- [should][conv:-] `crates/server/src/runtime/panes/tests/agent_conversation_ws.rs` のCopilot native actorでsetpgid失敗を捨てると同pgrpでも試験が成立する / 対応: setpgid成否とpgrp==pidをexecl前に検査して不成立時は終了。実物の一行差分再点検で解消、変更後の実WSは後続で確認。

D117追加WSの実行結果: 修正後のnative C fixtureで新Copilot1・共用Muse2・関連fork4が成功し、Shouldの成否確認は実行でも成立した。実GUIの同場所/別worktree NEW/cwd/Ready/初回通知とechoも成功。これらをD117限定着地の根拠とし、T4正式全体点検は未実施のまま。


## D118 限定点検（正式T4全体点検の前）
- 別Terra contextが直接AGYのreport専用root証拠、AGY argvの既存candidate/epoch/個体一度、hook優先とimage/Other退役を点検。`poll_resume`のhandle借用とclear_reportの衝突をrootがprobeを先に取得して解消し、実物の修正再点検済み。
- root cacheの初期捕捉失敗を必ず救済すべきとのShouldは、明示したfail-closed/best-effort方針を照合して撤回。証拠不足時の一回hookを保持しない制限は文書化し、失敗後もchild/reap所有は維持する。新しいretry/worker APIを追加する根拠にしない。
- 追加WS fixtureのC waitpid成否/正常終了検査と、返信ファイルの原子的公開を修正、同じ別contextで局所再点検し解消。controlled raw socket reportであり実vendor CLIのhook発火ではない。一般job predicateとfork previewの非許可は確認範囲で、実PTY入力の全面検証とはしない。
- 静的点検で未解決must/shouldなし。実型/WS/通常GUIの結果は以下の実行補完とtest-resultを参照。正式T4/task間/fresh finalは後続。

D118限定点検の実行補完: 修正した新WSを含む型検査と実行で、AGY1/Muse2/Copilot1が成功。一般rootを入力jobとしないPTY試験、観測全88件、通常GUI/SourceStartupを区別するGUIも成功し、rootが成功画像2枚を確認した。記録したscope/限界のままD118を着地させ、正式T4全体点検は継続する。


## D119 限定点検（正式T4全体点検の前）
- [must][conv:-] 新しいMuse投影を元recordの途中offsetで採用し得る / 採用前に完全行EOFかつ!skippingへ限定、2MiB超/末尾未完ではcallback0・完全EOFで1の試験を追加し、修正差分の独立再点検で解消。
- Root全読で設計の残bit巡回とcallback None時の1回制約を補完、最大2つの未完種類と最後のkindの次へ進むように修正。疎なmaskとNone応答時の別fileへの順送りを含む210件で成功。独立の修正点検は未解決must/should0。
- 数値parserは現利用量から共有し、AGY親子の不明をMainと推定しない。DBは同名schema2と未知版拒否のみで、旧版移行や別索引を追加していない。Web試験は既存のinclude対象に含まれる。正式T4/cross/fresh finalは後続。

D119実行補完: Source210/protocol1/Web3/型検査・通常build、既存Vueの5種・絞込/両ツール/追記/再入/出力と実SQLite非保存のGUIが成功。絞込で閉じるdetailsへ試験が追従しなかった点をprivate driverだけ補正し、製品・候補は同一。Rootは成功画像2枚とSQL safe結果を確認。新server unitは型検査済みで実行は正式T4に集約、正式全体点検は継続。


## D120 限定点検（正式T4全体点検の前）
- Cursor Node adapter/lock/任意依存の配布、core ID/成功時刻の境界とCursor Rust実行案を別Terraで局所点検し、具体的未解決must/should0。rootは全提案と原典CLI/公開SDK境界を直接照合した。
- root全読でAGY executableの実行権限、metadata RPCのid2 error、非stream CLIのexit成否を補正。catalog追加kindはcallerが消えても所有taskが同kind mutex・実子の終了・cache更新を継続し、timeoutでもsettledを待って次を許可する案を採用。Copilotは原典の参考8件とreference出所へ補完し、native model options bridgeと共有設定writer/分析元5選択を接続。
- [must][conv:-] 採用ConversationWindow.generateに旧2種だけの早期returnが残り、追加5種で要約ボタンが無反応 / rootが実物を読み除去、別Terraの修正差分再点検で解消。修正前candidate assetsを保存済みで、同じGUI/新serverによる送出の負対照と成功確認は後続。
- 途中のserver --tests型とWeb対象21件は成功、初回Web型コマンドのproject指定漏れを採用Vue用へ修正後、report bridgeのunion絞込の不足を明示条件で補正しvue-tsc/build成功。既存2種限定の無反応を試験済みとしない。
- 通常build/実GUI/追加unitの実行と正式T4/cross/fresh finalは後続。

- [must][conv:-] 分析の元5実行先をcodec/要求へ接続しても、WS dispatcherがMuse/AGY/Copilotのkindを書換えてunavailable拒否していた / 追加GUIが実CLI未起動を検出、rootが暫定書換え/拒否だけ削除。元5限定の厳密parseと認証・容量・start_report/authorityを維持し、別Terraの限定再点検で未解決0。新通常binaryによる実GUI成功は後続。

- [must][conv:-] 分析WSの修正後もReply::encodeがClaude/Codex限定で、有効なMuse生成文書を送れなかった / rootが実CLI probeで起動・JSON完了を確認後、Request/Reply共通の元5種validatorへ修正。別Terra runners-review-v4で未解決0。同じGUIで修正前失敗→server差替え後にカード表示成功。
- 要約旧guardの回帰は同じdriver/serverで旧assets送出0・修正assets送出1を確認し、4追加CLIの保存・再表示まで成功。CursorはSDKなしの既存unavailableを確認。実vendorモデルの受入や正式T4全体点検とはしない。

- D120最終追加差分の限定点検 runners-review-v5 はMust/Should0。catalog試験の同期競合という初期指摘は、lockのtokio-macros既定current_threadと同一poll内のstarted採取をroot/別Terraで照合して撤回。製品も試験も変更せず、不要な再コンパイルを追加しない。正式T4/cross/fresh finalは継続。

D120実行補完: server新binaryの関連73 distinct成功、初回のstate初期化失敗はumask0022の私有試験設定だけを077へ補正し、同じbinaryで成功。生成/保存/取消の保護は変更しない。通常候補/既存Vueの要約4追加CLIとMuse分析表示を確認。実vendor/正式T4全体受入の残差を保持してcheckpoint commitへ進める。

## D121 限定点検と統合途中
- rootはmain私有案1330行とhook案291行、安全parent試験deltaとhistory deltaを全読して採用。元Vueにない種類optionと独自timestamp parserは除き、一般入力/起動権限/period5/runner7を広げない。
- hooks-review-v1はMust/Should0。main-review-v1のUUID大小文字同一視のMustはraw source identityと一次exact joinの契約に照らして撤回。backend日付parserのShouldも一次にないため撤回、既存Vueの不正日付表示は表示側の既存問題として分離する。
- [should][conv:-] Grok lookupの空重複directory拒否に対し履歴側は有効file後だけ数えていた / UUID directoryを開いた時点で集計し、空重複を一覧/再開とも除外、一意な別IDは保持する試験を追加。main-review-v2で修正差分の未解決0。
- 初回型検査でhook Providerの可視性不足2件を検出、runtime内だけへ公開範囲を補正。Web型検査でcurrent reportの5種重複unionを検出、既存ConversationSourceをmap/投影/返却型で共有する補正を行った。まだ実行中の検証は受入件数へ加算しない。

D121実行補完: 通常pairと採用Vueで両providerの現在本文→元All検索→一回再開→新pane/run/実argv/cwd/同ID本文を確認。日時Shouldは旧assetsのtime1/期待0失敗→同binary/同driverで修正assets成功、rootが3画像を開き、date-review-v3で未解決0。新serverの追加/関連8件も成功し、Source報告と一般入力・forkの境界を維持。正式T4全体reviewの代替にはしない。


## D122 限定点検（実装・検証中）
- domain-review-v1はMust2。root先行発見のprotocol json feature条件漏れを既存構成と同じcfgへ修正し、default featureの型検査を確認した。
- [must][conv:-] 空のCursor after観測がgeneration上限を消費し、数値を一度も報告しない通常afterの繰返しでsticky invalidへ到達する / 固定TS cursorTurnFieldsの空観測拒否をroot照合、CLI/raw・budget後・独立decoder・直接typed Accumulatorの入口でhas_observationを共有して拒否。4097空観測後に正常数値を採用する対象試験を追加し成功。domain-review-v2で追加Must/Should0。
- server-review-v1は本文なしCursor数値行の最終foreground再照合をMust、数値invalid時のrunning runner取消遅延をShould。修正私有案を準備中、サーバー側は未採用・未検証である。正式T4 taskcheck/cross/fresh finalとは区別する。

D122 server修正の限定再点検: numeric-only scopeのprovider originを最終同期発行でも検査し、endedはreport/配置/numeric gateを監視するよう修正。server-review-v2で未解決Must/Should0。追加専用peer試験のheadless表現を独立点検し、開始前に実socketをclose、正after採用後に再接続して初回Usageを要求するfixtureへ修正、server-tests-review-v2で追加Must/Should0。socket close直後のserver lease破棄を別assertした証拠やticket helperの二度目kernel captureの証拠とはしない。

D122実行補完: 同じ通常pair/採用VueでGrok/Cursorの数値・費用／モデル／effortとsource切替消去、Cursor設定versionの実生成物による負対照→正例、更新後server14件が成功。source freezeを守り、domain/protocolの短検証・独立修正点検後に重いbuildを各1度だけ行った。未解決Must/Should0の限定checkpointとしてcommitする。work全体の独立最終reviewを済ませたとは扱わない。

## D123 限定点検（正式T4全体点検の前）
- 適用前root点検で3点を補正：`provider_children.rs`の子leaf probeで`search.partial`/`changed`を局所隔離し親再検証への波及を防止、`provider_selected.rs`の`updated_at`を`u64::try_from`化および子重複/partial時の早期`Ok(None)`（`grok_uses_child_ledger_and_formal_terminal_history`の失敗から修正）、`SubagentUsagePanel.vue`の履歴時`birthWitness`除外と`identity`整合、`web/src/child-usage.ts`の`source`型絞込み。
- 別コンテキスト独立点検（30 owned files）はMust3/Should0。
  - [must][conv:-] `probe_page`が共有`Search.visited`/`names`を予約せず多数子で親再検証が`IdentityChanged`になり得る / 対応: `Search::has_budget`（bytes/dirs/names/cutoff時間マージン）を追加し必須leaf(256KiB/64/500/250ms)・任意model(512KiB/96/1000/350ms)を制限、30子回帰試験（時間マージン追加前はcutoff超過で失敗→追加後PASS）で確認。
  - [must][conv:-] 終了済み現在attemptへの別`eventId`の`subagent_finished`が`fact.terminal`を上書きする / 対応: `provider_children_fold.rs`で`!fact.active`時に`self.invalid = true`とし回帰試験を追加。
  - 既出`(child, attempt)`への重複`subagent_spawned`をinvalid化すべきとの指摘は、原典`GrokSubagentRecords.ts:47-48`および`design-v2.md:9`（「同じspawnの再送は無作用」）と照合し取り下げ。
- 修正差分のみの独立再点検でMust0/Should0を確認。通常release `soda`、隔離GUI（`grok-child-history.png`目視確認）、対象server8件が成功。正式T4全体点検・cross・fresh finalの代替にはしない。

## D124 限定点検（正式T4全体点検の前）
- 別コンテキスト独立点検（`crates/agent-usage/src/source/todos.rs`）は Must 0 / Should 0。共通スナップショット形式のみの一致、最新不正時のfail-closed（`Limited`）、未検出時`Unsupported`・明示空`Available([])`、および`still_named`・重複ディレクトリ拒否の維持を確認。正式T4全体点検の代替にはしない。

## D125 限定点検（正式T4全体点検の前）
- 別コンテキスト独立点検（Cursor正式子履歴23ファイル）は Must 3 / Should 2。
  - [must][conv:-] `Inbox::drain`が`read_record`失敗/取消時に受領済みhook報告を永続喪失する / 対応: `peek()`＋コミット時のみ`consume(rev, consumed, overflow)`へ変更。
  - [must][conv:-] 再開後の子`Observation`が変更後`child_meta`へ旧`terminal`を引き継ぐ / 対応: `Observation`で旧`terminal`を引き継がず`None`を代入。
  - [must][conv:-] WALモード`store.db`＋`-wal`複製を`SQLITE_OPEN_READ_ONLY`で開くと`-shm`不在で回復失敗する / 対応: 私有`0700`一時ディレクトリ内の複製を`SQLITE_OPEN_READ_WRITE | SQLITE_OPEN_NO_MUTEX`（`CREATE`なし）で開き`PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;`を設定、WAL未checkpoint試験を追加。
  - [should][conv:-] `agent_type`長上限がRust(200)とWeb codec(64)で不一致 / 対応: 送信時に`label_utf16(..., 64)`で統一。
  - [should][conv:-] `Read::Usage`が`snapshot_seal`/context変更時に選択を失効しない / 対応: 不一致時は`Err(changed())`を返却。
- 修正差分の独立再点検で Must 0 / Should 0 を確認。正式T4全体点検・cross・fresh finalの代替にはしない。

## T4 タスク点検ログ
- [must] `crates/server/src/runtime/ws/conversation.rs:781` の Codex `ChildTranscriptRead` が `selected.live` を検査せず、停止済み Codex 子の本文読取で `success_until` を 30 分延長してしまう / 対応: `page.status == "ok" && selected.live && history.is_none()` に修正済み。 [conv:-]
- [should] `crates/server/src/runtime/agent_usage/codex_children.rs:248` の `Broker::codex_children` が `read_record` 前および失敗時に `state.view = None` をクリアせず、待機中 `codex_selected::Proof::publish` を失効しない / 対応: `read_record` 前に `state.view = None`、失敗時に `scan` と `view` をリセットするよう修正済み。 [conv:-]
- R1 report 2 → 修正後 R2 は `CHECK: ok` / `FINDINGS: 0`（CLI report 0）。正式配布・別 worktree smoke・全画素比較・fresh final は T7/test/review へ継承。

## T6 タスク点検ログ
- [should] `crates/server/src/runtime/desktop_share/settings.rs:364,398,434` の `DesktopSettingsStore::execute` が、途中の `grant.publish` 失効（ログアウト／接続失効）を `Kind::ConditionChanged` に丸めて `Error::Conflict`（HTTP 409）を返していた / 対応: `grant_revoked` フラグを追加し、`settled.effect == TargetEffect::None && !changed_on_disk` かつ失効時は `Error::Unauthorized`（HTTP 403）を返すよう修正済み。 [conv:-]
- R1 report 1 → 修正後 R2 は `CHECK: ok` / `FINDINGS: 0`（CLI report 0）。実 OS 画素／入力・files・他 OS の残差は維持し、正式配布・別 worktree smoke・fresh final は T7/test/review へ継承。

## cross タスク点検ログ
- [must] `crates/server/src/runtime/http.rs:1246-1255` に `assets.rs` へ追加した 4 静的パス（`/assets/microphoneWorklet.js`・`/theme-boot.js`・`/logo.svg`・`/fonts/nerd-symbols/SymbolsNerdFontMono-Regular.ttf`）の Axum ルート登録が抜けていた / 対応: `http.rs` に 4 ルートを `get(super::assets::serve)` で追加済み。 [conv:-]
- R1 report 1 → 修正後 R2 は `CHECK: ok` / `FINDINGS: 0`（CLI report 0）。旧 `web/src/App.vue`・`web/src/style.css` の本番非混入、`#soda-native-agent=...` 経路維持、保全 WIP 2件・未採用候補 2件の維持を確認。

## 独立最終レビュー（fresh final — Round 1）
- 対象: コミット `68589688` までの最終差分・全 AC（AC1–AC8, AC-I1–AC-I5、`aidev coverage` 13/13 100%）・正式 `test-result.md` 証跡・`AGENTS.md` および規約（`e2e-observe-browser`, `regression-negative-control`）。
- 判定: **approve**（`MUST: 0 / SHOULD: 0 / NIT: 1`）
- [nit][conv:-] `docs/migration/frontend-audit.md:48` の「証拠と限界」節が T1 静的解析時点のままのため、deliver の台帳同期に合わせて T7/正式 smoke 後の実測結果と残差参照へ更新する。
