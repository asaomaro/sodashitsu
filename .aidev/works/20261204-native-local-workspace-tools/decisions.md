# 決定記録

## D1: 通常のローカルPJ作業を一つのfull/autonomous workにまとめる

- 背景: 全Rust移行の自律継続・利用者の操作単位での分割という既存指示と、固定台帳T9.04.workspaceの残件に基づく。前workの通常TUIファイル送信はf684ddc6でmain統合・push済み。
- 決定: 通常TUIと通常認証CLIでPJを設定し、ファイルを探す・読む・編集/保存・結果確認、Git読取りと端末復帰までを扱う。CLIの作業先作成/改名/終了も同じworkspace選択の入口として含める。full/autonomous、上流Sol medium、実装/検証/独立点検Terra medium。rootが一次source照合・実行・Git・state/metrics・チェックを所有する。
- 理由 / 代替案: サーバー/CLI/TUIやAPIごとのmicro workに分けない。一方、会話の作業先固定と、その後のメモ等への適用はworkspaceの明示選択とは独立した利用者ゴールであり、このworkへ混ぜない。SSH書込みや永続ビュー配置も独立範囲。変更が数十ファイルを大きく超える見積もりならdesign/tasksで利用者ゴールを再評価する。
- 影響: 固定T9.04.workspaceは本workだけで全残範囲を閉じたと見なさず、researchで他の残件を具体化し証跡が揃うまで重みを加算しない。既存のweights/ID/baselineを変えない。元repo・固定TS・稼働サービス・実state/資格へ変更しない。各task commit/push、独立最終/strict後のno-ff main統合後も次の利用単位へ続ける。

## D2: 結果の再発見と対象IDの出所を受入へ明示する

- 背景: requirements独立R1で初回保存応答喪失と画面閉鎖後の追跡、CLIの相対パス/文書IDのPJ出所、CLI終了確認の主体に3指摘があった。
- 決定: AC4へ保存送出前に得た文書IDの再発見と有効な元session/追跡期間の再照会、AC2/3へworkspace/PJから得たscope/文書IDの対応、AC1へCLI終了確認を明記する。TUIのAC-I2から新規CLI操作を除く。
- 理由 / 代替案: 追加の永続状態や新プロトコルを先に要求せず、現行の文書IDと認証境界で利用者が不明結果を確かめられる条件を定める。
- 影響: research/designは結果・draftの表示所有と送信権限を分け、既知のIDを隠さない。要件範囲は変えずR2で内部一貫性を再点検する。

## D3: 発行済み文書IDをCLIの保存先とし、終了Busyを無効果と決めない

- 背景: researchでReadReply/WriteStatusにworkspace/PJのechoがなく、既存保存IDがsessionとPJ epochに束縛されていることを確認。workspace終了はPOST/DELETEともstop要求後Busyの分岐がある。
- 決定: 一覧・検索・読込はworkspace→scopeを照合してその文書IDを出し、save/statusはその完全IDを唯一の対象にする方向をdesignで確定する。異なるworkspace/pathを添えて上書き先を変える入口や、未検証の組合せを「検証済み」と表示する実装は作らない。終了Busy/応答不明を処理なしとして自動再試行しない。
- 理由 / 代替案: 保存の直前に別の新規読込/新規ticketを作る案や、クライアントの編集可能なcontextを権限として扱う案は不要。既存サーバーのepoch・文書ID・結果照会を利用できる。終了は状態確認と新しい明示操作を分ける。
- 影響: requirementsの対象を変えず、AC2はworkspace付き一覧/検索/読込、AC3/4は読込由来のIDと結果照会に対応させる。scope/文書の由来を各CLIの出力で辿り、旧結果を現PJとして表示しない。

## D4: 通常workspace入口と原文を持つ有界editor、既存の保存契約を採用する

- 背景: researchは通常HTTP/実管理WS grantを使えること、TSのフォーム用部品が制御やTABを変換すること、既存modal中の切断では自動再接続が抑制されることを示した。
- 決定: 通常CLIはworkspace配下に通常認証用の操作をまとめ、担当用work経路は変更しない。TUIは未使用のprefix+wを候補に一つのPJ/ファイル画面を設ける。raw UTF-8本文とbyte境界cursor・表示projectionを分離し、元のCRLF/TABを保つ最小editorを用いる。既存ファイルDTO/保存broker/Git engineと現在のpause/描画ACK境界を再利用する。draftと一回の保存記録は有界に保持し、新規の送信権限と結果表示を分ける。
- 理由 / 代替案: 外部エディター/別JS基盤/一般IDEの追加、旧TS wireやフォームquirkの再現、新しいサーバーFS/Git実装は不要。PJ設定のcookie-only化や任意connection IDの生成ではなく、welcomeから検証した実IDを管理Socketへ保持する局所変更を使う。
- 影響: designでCLI構文・キー表・状態/所有と切断時の退避/報告を具体化する。未保存のkeyboard quitは確認へ通し、Signalとは分ける。保存結果の照会は元IDだけで行い、元runの存在しない復帰では入力を開放しない。50ファイル超の兆候はtasks前に見直す。

## D5: PJ操作・保存記録と編集の所有を別に照合する

- 背景: design独立R1で自己PJ変更と共通generation gate、遅いsavedによる新しい編集のdirty解除、dirty/待機中の記録導線、確認中の所有変化、CLI終端失敗の出力に5指摘を得た。
- 決定: 送出前のconfigは旧PJまで照合し、送出後のjournal保存は記録IDと世代へ束縛する。現PJ採用は同じ物理管理接続/workspace/runと最新の希望PJ一致で別に確認する。保存は送出時のdraft revision/hashと現在の全文・owner/docを一致させた時だけdirtyを解除する。未解決保存中は本文を凍結し、Ctrl+Rでdraftを保持して記録へ行き戻る。PJ/run等の失効で開いた確認と未確定のquit意図を退役し、旧draft/結果を表示用として保持する。
- 理由 / 代替案: 全ての返却を旧PJ generationへ一律に束縛すると自分の変更完了も拒否する。一方、記録の同一性だけで現在の編集を清算してはいけない。記録専用の導線を設け、破棄しないと照会できない画面にしない。
- 影響: CLI saveのsaved以外の終端はstderrに完全receiptとIDを含む失敗/不明として定義し、status観測の終了0と区別する。designを局所修正してR2で再点検し、architectureで型・所有を分ける。

## D6: 記録へ移るときの読取待機を取消し、安定画面へ戻す

- 背景: design R2で、Ctrl+Rが入力generationを進めた後に旧読取の待機画面へ戻ると完了できなくなるshould1を得た。R1の5指摘は解消済み。doccheckは2回の上限に達した。
- 決定: 一覧/検索/読込のHTTPと要求generationを取消しloadingを解除する。記録の戻り先は最後に描画済みの同ownerの安定した画面とし、自動再読込はしない。送出済みsave/PJ操作と結果IDはこの取消と別に所有する。
- 理由 / 代替案: 読取を自動再開するより、画面を戻して利用者の新しい明示操作に委ねる方が境界を単純に保てる。サーバーへ受理された保存を取消したと誤表示しない。
- 影響: rootの局所補足として記録し、doccheck R3は作らずarchitecture独立点検・実装taskcheck・cross・新しい最終レビューへ渡す。

## D7: 型の検証、通信の寿命、表示と送信権限の責務を分ける

- 背景: designは現行HTTP/実管理WSとCLI/TUIの新しいclient境界、modal/draft/受理済みIOの異なる寿命を持つ。protocol4.5の境界変更・複雑なデータ/状態遷移に該当する。
- 決定: architectureで、既存apps等のcoreに置く認可を持たない応答検証と、welcome IDを保持する既存管理Socket、CLI/TUIそれぞれの認証/HTTP所有、TUIの原文editor・操作controller・表示専用記録を分ける。新しい汎用frameworkや別crateは作らず、必要な共通型だけを既存crateへ足す。
- 理由 / 代替案: 型のparseはgrantではなく、受理済み保存は画面取消と別。旧PJの応答を現draftへ流すことと、旧結果を表示することを同じ判定にしない。閉鎖後に未完読取の画面を残さない。
- 影響: D6の局所補足を独立architecture点検へ明示して渡す。CLIとTUIの具体ファイル/依存を確定し、tasksは3〜4の操作単位へまとめる。異なる同waveのCLI/TUIが実ファイルで分離できる場合だけ並行し、重なれば直列。rootが全実行・チェック・Gitを所有する。

## D8: 返信にないpathを検査せず、永続期間の記録をSignalsへ置く

- 背景: architectureの根拠をrootが追読し、commit差分にpath echoがないことと、Viewerの置換ではSignalsを移送する既存構造を確認した。
- 決定: Gitのpathは型付き要求/要求generationへ束縛し、既存型のvalid_forがある返信でのみ追加照合する。TUI実行期間のdraft/記録はSignals内の有界WorkspacePersistentへ置き、HTTP/画面/入力権限はcontrollerへ分ける。
- 理由 / 代替案: 返信にないfieldを補完して検証済みにしない。新Viewerの直接fieldを初期化して結果を失う構造を避け、既存の再接続/機器制御の受渡しを使う。
- 影響: designの記述を局所補足しD6とともにarchitecture独立点検、T1/T3点検と新しい最終へ渡す。上流doccheckのR3は作らない。

## D9: 遅いPJ操作の現画面採用に、後続変更のフェンスを加える

- 背景: architecture R1で、同じ接続/runのまま希望PJから他PJを経て希望値へ戻った場合に、path一致だけでは遅い旧結果が現画面を更新できるmust1を得た。
- 決定: 操作中に観測した最初の希望PJへのgenerationを候補として固定し、別のPJ遷移/owner失効を観測したら自動採用候補を永久に退役する。さらに成功journalの内側source_revisionと、最新stateを確認した後の同epoch/同workspace catalogのsource_revisionを一致させて採用する。一致しない後続publicationや確認不能では元記録へ成功を残すだけとし、新しいscopeの利用は現PJを再確認する明示操作へ委ねる。
- 理由 / 代替案: 希望値の一致だけで旧応答を現contextへ採用しない。既存catalogのrevisionを使うため新wire/サーバー権限は不要。無関係な更新でも自動採用を見送る場合があるが、変更の再送や既知の成功結果の破棄はしない。
- 影響: designのTUI採用条件とarchitectureを局所補足し、architecture R2とT1/T3点検・結合・独立最終へ渡す。サーバーが後から変更されない保証ではなく、最後の観測点と受信済みイベントのフェンス。古いdraft/文書の権限は復活させない。

## D10: 結果不明で存在しないreceiptを要求しない

- 背景: tasks R1で、応答喪失のunknownにも完全receiptを要求する書き方がmust1となった。
- 決定: 検証済みreceiptが存在する失敗と、初回応答喪失でreceiptがない結果不明を分け、後者も送出前の文書IDを必ず出す。同IDのstatus観測で追跡する。
- 理由 / 代替案: 未観測のreceiptを捏造できない。designの既知resultのみ出す条件に揃える。
- 影響: T2の試験記述を補足しtasks R2へ渡す。T4の実経路・正式スモークはtest工程で消化し、coding承認時に未チェックで残す場合もtest完了まで受入しない。

## D11: T1のファイル担当を分け、受入タスクは維持する

- 背景: T1は共有型と通常CLI操作をまとめた利用単位で、共有型作者から公開APIが確定した。CLIファイルはまだ未編集。
- 決定: 同じT1内でapps/management-client担当とsodactl担当をTerra mediumの別contextへ分担する。ファイルは完全に分離し、rootは全作者STOP後に統合・検証・一つのT1 taskcheckを実施する。
- 理由 / 代替案: 公開型と実IDgetterの形が定まりCLIの編集を安全に始められる。work/taskや受入件数は増やさず、片方だけでT1を完了としない。共有API変更はrootが両担当へ連絡し、範囲が重なる場合は直列へ戻す。
- 影響: API名は候補名からProjectCatalog/ConfigOperationへ確定。coding完了後のテスト/Git/台帳所有はrootのまま。

## D12: 未知応答は確定拒否に使わない

- 背景: T1 taskcheck R1で未知config errorと未検証401/403を確定拒否/未送信として扱うmust2を得た。
- 決定: config journal errorはcontrolの9種類とjournalのdeadline（closedは重複）に限定し、HTTP認証拒否も有限なstatus/codeとstrict bounded JSONで確認する。正しい認証拒否はrejected/exit3、不明な送出後応答は元ID付きunknown/exit1。
- 理由 / 代替案: 未知の応答から無効果を推測しない。raw bodyや未知のerror文字列を診断へ混ぜず、既知journalだけを残す。
- 影響: R2独立再点検0。新しい回帰4件で全3package194件PASS。T1実CLI16コマンドPASSは新CLIと受入済み固定serverのAPI結合確認であり、work全体の正式pair/最終受入はT4で行う。

## D13: 回帰fixtureは単独実行時もTLS初期化を所有する

- 背景: auth負対照v2の単独filter実行で、意図したassertの前にreqwestのcrypto provider未初期化panicになった。全体190/194件実行では別テストの初期化に依存していた。負対照として不成立、sourceはbytes/mode一致で復元済み。
- 決定: fixture自身で既存ring providerの初期化を行い、単独正例を保存してから新ラベルv3の負対照を行う。
- 理由 / 代替案: setup失敗を修正の検知と誤計上しない。製品transportでは既に初期化済みで、変更は試験fixtureだけ。
- 影響: taskcheckの上限2回に達しているためR3は作らず、この一行の局所修正もcrossと新しい独立最終で再点検する。v2の失敗生出力を残す。

## D14: T2とT3はファイルが分離する範囲で並行実装する

- 背景: T1が実経路・回帰・負対照・独立点検を終えてd8a4d1d0でpushされ、T2/T3の依存が充足した。
- 決定: T2はsodactl/workspaceのdispatchとfiles/gitのみ、T3はTUIとserverの出口・TUI依存manifestのみ担当する。T3内部はeditor.rsだけ別Terraへ委譲し、controller/transport担当とAPIを先に共有する。rootのsource freeze/build/testは全作者STOP後に行う。
- 理由 / 代替案: 実ファイルが重ならず、共通APIはT1で確定済み。work/taskは増やさず、実装のみの部分完了を受入率へ加算しない。
- 影響: T2/T3は独立taskcheck、T4はcrossとfresh final。CLI全コマンドusageはT4の手順と同時に更新する対象へ明記した。

## D15: 暫定uncertainのPJ記録を後続settlementへ進められるようにする

- 背景: rootがT3のPJ記録と現server journalを照合し、IO中の期限超過uncertainを永続終端と扱うと本当の成功を受理できず、新PJ変更も早く許す点を見つけた。
- 決定: 元operation ID/generationの観測を維持し、uncertainはunresolvedとして後続のsucceeded/rejectedを受けられるようにする。再POSTは許さず、期限後は手動の同ID照会か確認付きローカル記録の取り下げへ進む。
- 理由 / 代替案: status名だけで実IOの終了を推測しない。serverが所有するaccepted IOの確定結果を失わない。
- 影響: project helperへ局所修正とuncertain→succeededの回帰を依頼。T3taskcheck、実経路とcross/fresh finalへ申し送り。

## D16: T3の編集を保留し、T2を独立して検証する

- 背景: T2作者・独立点検が完了した一方、T3は結線途中。T2の成果を検証せず長く留めないよう全作者が編集STOPした。
- 決定: cargo fmt -p sodactl、既存release lockedのsodactl試験・ビルド、normal CLI/実files/Git、文書ID照合の負対照を実施しT2だけコミットする。TUIの未完成ソースはコンパイル/受入しない。fmtのmetadata処理でTUIの既存apps依存辺がCargo.lockへ同期されたが、新packageはなく、その一行はT3の未コミット範囲に残す。
- 理由 / 代替案: 同時編集のない固定sourceで既存CLIも回帰確認でき、T3の完成とは別に検証できる。scopeの実経路v1はrootがPJを.git配下へ作ったため既存managed_rootで拒否され、v2はusernamespaceのroot-owned loader確認でGit unsupportedになった。製品の保護を緩めず、通常の一時PJと既存terminal_remote_git_namespaceと同じbyte一致loaderのprivate bind方式を使う。host loaderのmetadata/hashは前後一致。
- 影響: 修正したfixtureのv3はnormal CLI22コマンドPASS。v1/v2の失敗生出力も記録し、T2未完扱いを解く前に負対照と同正例を通す。T2チェックポイント後はT3編集をすぐ再開する。

## D17: 実TTYで見つかった連続PJ操作の採用寿命を直す

- 背景: normal v2で通常両TUIの編集/保存/手動結果照会/同PTY復帰はPASS。PJ set→検索（mode/case/一致行）→編集の既定続行/確認破棄→PJ clearではserverの変更後、2回目の画面採用がTarget changedで止まった。adoption_triedがoverlay全体のboolで、初回後に残るのが原因。また空のworkspaceラベルではヘッダーにIDが出なかった。
- 決定: 自動採用の試行と保留catalogをoperation IDと記録generationで束縛し、新しい明示操作の候補を独立させる。旧候補が新記録を更新できないことを検証する。ヘッダーは空ラベルでも対象UUIDを辿れる形にする。
- 理由 / 代替案: 無条件再照会やD9フェンスの撤去で直さず、所有する記録の寿命へ合わせる。初回basicfixtureがSaved自動観測を待ったのはrootの誤りで、仕様どおりrで手動照会するv3は8.304秒PASS。
- 影響: v2 frozenのowner/publication NCを先に記録しsource復元後、作者へこの2修正を再割当て。T3taskcheck R2と新normal pairで両実経路を再確認し、T4全体の受入へ進む。

## D18: 対象変更後の旧一覧と戻り先を退役させる

- 背景: v3 normalで387unit/R2独立指摘0、adoptionのfix-only NC失敗と同保存正例PASS、normal両入口basic7.939秒PASS。連続PJclearの採用は直ったが、Esc後に(no project)の下で旧sample.txt一覧が表示される実不具合を確認した。
- 決定: Ui.invalidateで旧対象の戻り先とrows/path/selection/scrollを退役し、原文draft/操作記録はpersistentに保持する。clear後のEscと新一覧待ちを限定回帰で検証する。
- 理由 / 代替案: fixtureを二重Escへ変更するだけでは旧一覧を現在の一覧として表示する問題が残る。対象切替時のUI寿命として直す。
- 影響: T3taskcheckは2回上限なのでR3は作らず、この局所修正をcrossとfresh finalへ渡す。T3/T4の受入は新pairの実経路再通過後まで保留。未計画探索はSignalsの別初期化machine/ownership_tests.rsの1件（root不具合3群をlookupとする先の作者報告は訂正）。

## D19: 実statusで確認したrun交代を通常読取失敗から区別する

- 背景: T4の遅延read→元pane stop/startで、応答前のstatus検査が不一致を検知したがUnknownへ潰し旧一覧が残った。保存の防止は機能しているが設計114の画面退役に未達。
- 決定: Ok(false)だけを型付きTargetChangedとし、通信失敗Unknownと区別する。確認済み失効では旧UI/読取generation/draft保存権限/採用候補を退役し、送出済み記録は保持する。PJ自身の最初の希望値generationの観測はD9どおり保持し、run失効と混同しない。
- 影響: testからcodingへ差戻しを記録。T3を再検証してコミットし、全10ケースとcross/fresh finalへ渡す。SSH大容量の既存時間切れは受入済み旧pairでも同一失敗のため退行とせず、範囲を明記して残す。
