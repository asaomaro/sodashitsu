# 決定記録

## D1：親T13.01の残りを次の利用単位としてfull/autonomousで進める

- 背景: 利用者は全移行タスクをaidevで自律継続し、各task local commit、最後までpushしない方針を指定している。先行のlocal/SSH複数ファイル転送は8a4f29d2で着地した。
- 決定: 出力パス/OSC8fileから実体を開く・取得し、同一マシンの確認可能な元パスを使う一連操作を一つのfull workにする。共有server/SSH/Vue/OS起動/有界取得のためlightにしない。同じfeature branchとローカル履歴を維持する。
- 理由・代替案: APIや層ごとに別workへ細分しない。親の明示未完項目と現物のsafeLink(HTTP/Sのみ)を照合し、既受入のコピーを再実装しない。
- 影響: dependenciesは先行work。requirements/research/design等の上流はSol medium、実装/テスト/独立code reviewはTerra medium。rootが原典照合・承認・state/metrics・commitを所有する。charterは存在せず、利用者判断を要する新しい製品方針の変更はない。

## D2：原典で裏づけのない利用制限を要件に持ち込まない

- 背景: 上流準備メモにはnative入口での同一実体立証必須、一般Web一律download、管理パス一律拒否などの未照合案があった。rootは固定TSのFileTransfer/FileAccess/FileOpenerと案内を直接読んだ。
- 決定: auto/local/remoteと通常Webでのlocal opener、local dir open、SSH常時remoteを参照する。元パスはURI・実在・種類/サイズの対応により判断し、不成立は内容があれば既存コピー、URIだけなら拒否を案内する。
- 理由・代替案: 端末文字列は候補であり権限ではないが、通常認証と現在の対象・OSユーザーの権限を別途確認する。原典未照合案を新規の証明基盤や不要な利用制限の根拠にしない。
- 影響: researchで現行Rustのgrant/cwd/FDstream/accepted effectを照合し、具体的な安全境界と上限・原典との差をdesignで確定する。旧Nodeの形式や遷移癖を再現しない。


## D3：URIだけのローカルディレクトリも元パス利用の受入に含める

- 背景: requirements独立第1回は対象とAC4の不一致を1件指摘。rootが直接読んだ固定TS FileTransfer.localPathsは、内容Fileがない場合も確認済みdirのパスを返す。
- 決定: 同一マシンの実在file/dirのURI全件対応をAC4の成功条件に含め、内容付きでは通常fileの件数・順序・種類・size照合を必要とする。内容を持たないURIの確認失敗は未確認pathを貼らない。
- 理由・代替案: 元パスを渡すこととフォルダ内容を送ることを混同せず、原典の一連操作を適切な利用単位で扱う。
- 影響: 第2回の文書独立点検で再確認する。rootは受付前の取消/失効と受付済み効果の要件も相互参照し、AC3とAC-I4の順序を明示した。


## D4：重複するドロップ条件をAC4へ一元化してresearchへ進む

- 背景: requirements第2回の独立点検は、AC4の修正に対してスコープの旧重複条件が追随しない不整合を1件指摘した。
- 決定: スコープをAC4参照へ最小修正し、2巡の上限で再点検を増やさずrequirementsを承認する。条件自体はD3と同じで新しい製品判断を増やさない。
- 理由・代替案: 一元化したACをdesign/tasks/testの入力にし、同じ条件を複数箇所で更新する手戻りを避ける。
- 影響: 原典/現在Rust/HTTP download/OS opener/キーボードUIに未確定があり、researchを自動実施する。第2回が0件だったと記録せず、designと最後のfresh reviewにこの最小修正を引き継ぐ。


## D5：標準downloadの実ブラウザー確認を設計材料に追加

- 背景: 全量Blobを避けてHTTP streamへ繋ぐ際、非同期照合後のdownload gestureとcookie/filename処理の成立を確かめる必要があった。
- 決定: rootが所有する隔離fixtureとheadless ChromiumでAPI確認を実施し、research F22として原値・範囲を追加した。
- 理由・代替案: 実機で未確認のpopup/gesture制限を仮定して常時の追加確認UIを増やさない。標準のattachment/anchorで成立する条件を使う。
- 影響: 製品のstream/物理所有/SSHの受入は後で実施する。設計の実装方針・OS側のopenとaccepted effectの詳細はSol mediumが具体化中、承認と一次照合はrootが行う。


## D6：実際に起きたdebug buildの再発を作業規約で抑える

- 背景: 先行workの委譲検証で、既存release target指定を取り違えてdebug compileが始まり、中断と追加の待機が必要になった。
- 決定: AGENTS.mdに、この移行作業のRust検証はrelease/locked/既存targetとし、正例binaryを保存して同じ検証の再compileを避ける手順を記載する。
- 理由・代替案: 利用者が求める軽量化と検証の効率を実作業へ反映する。debug全体を今回生成物とみなして削除せず、ユーザーや他作業の成果物を保護する。
- 影響: 今後の実装/テスト委譲で同じ規約を読む。新しいビルド手段や製品機能、追加テストは作らない。


## D7：小型制御と有界downloadを分離し、通常OSの利用範囲を保つ

- 背景: researchでgeneric relayの全量4MiB制限、anchorのcustomheader不可、既存SelectedFile/IoOwnerと別用途のartifact権限を確認。Sol mediumが通常認証の制御と専用取得チャネル、現在runの所有をdesignに具体化した。
- 決定: 小型JSON HTTPと、対象側一回UUID・cookie/物理scopeに結び付く専用GET/TerminalFileDownloadを採る。generic上限全体の緩和と全量Blobは採らない。既存FD/IO部品を最小拡張し、copyのFIFO/20秒/引用を共有する。openerは受付と子回収を所有し、未spawnを示すtyped open_unavailableだけdownload fallbackにする。
- 理由・代替案: 全経路を新しいcapability frameworkや別FS engineに置換しない。通常認証のOS可読範囲をPJ内やnative専用へ狭めない。rootはLinuxの実行拒否suffixを原典の .desktop/.appimage/.run/.jar と実行bitに揃え、非実行の .sh と汎用data .binを一律拒否する案を除いた。
- 影響: body pollからwrite/flush/physical muxまでのguard、受理済みbytesの回収不能、一般Linuxpath型、2秒のopener応答と独立4reaper、stream180秒/idle15秒等を仕様に明記。WSL用wslview/Windows連携はこのworkで追加せず、通常Linux desktopのxdg-open/取得fallbackを受け入れる。他OS実機は親の検証に残す。複数境界と状態を跨ぐためdesign後にarchitectureを実施する。


## D8：効果と輸送の状態・枠・取消を一意にする

- 背景: design独立第1回は用途/状態2must、locality/枠/GUI取消/曖昧なdrop対応4should、根拠1nitの計7件を指摘。
- 決定: openとdownloadの用途照合、opener受付→spawn→2秒/子終了とtransport EOF/最終flushのstate表、live64/WS8と軽量終端64/WS8の別枠を具体化。手動local優先を保持し、same-name/sizeのFileが複数ならcopyを使う。
- 理由・代替案: 自動の再ダウンロード/起動を増やさず、すでに試したnative downloadの阻止をWebが確実に観測できると仮定しない。末尾のA側輸送中の取消も、B台帳の複製ではなくactive4個のstop handleで所有する。
- 影響: 第2回doccheckで前指摘と修正差分の整合を確認。一般FS lookupと既存IoOwnerのWork型/責務の接続はarchitectureで具体化し、存在しないcallback APIの流用を実装者へ要求しない。


## D9：design第2回の具体的な穴を最小修正し次工程へ引き継ぐ

- 背景: designの第2回独立点検はtarget未検証取消1must、opener時計/既知失敗/A側輸送結果3should、失効記録1nitの計5件。CLI reportを修正前に記録済み。
- 決定: 同一target照合後の停止、非終端accepted、既知の失敗コード、A自身の輸送観測、evict後404を最小修正する。第3回doccheckを増やさない。
- 理由・代替案: 点検回数を増やして設計を全面改稿するより、指摘の原因と対応を明示し、構造設計で実際の型・所有へ落とす。第2回を0件と記録しない。
- 影響: architecture独立点検と最終fresh reviewに、この修正の整合とA/B所有境界を引き継ぐ。既存IoOwnerには汎用lookupがないため、構造設計で独立の有界lookupとFD/readの責務を明示する。


## D10：lookupと固定FDのIO枠を実在するAPIに分離

- 背景: rootがcrates/artifacts/src/io.rsとcrates/persist/src/operation.rs、PTY working_directoryを直接読み、IoOwnerはOpen/Stat/Readだけで汎用lookupを実行できないことを確認。
- 決定: metadata/cwd/候補一括には既存OperationPoolの専用2枠、FD open/stat/readには専用IoOwnerの4枠・待機8を使う。最大6 blocking、lookup待機なし、各5秒。designの資源表を整合させる。
- 理由・代替案: coreへPTY型やサーバーcallbackを持ち込む拡張より、既存のowned blockingの責務に合う。新しいworker engineは作らない。
- 影響: architectureで両者の型・寿命・実収束を具体化する。D9の最小修正と併せて次工程とfresh reviewが独立再確認し、designの第3回点検は作らない。


## D11：既存FD walkの通常パス分岐と輸送の完了観測を具体化

- 背景: Sol mediumの構造案をrootが実在APIと一次資料で照合し、独立点検第1回はflush確定点1must、A自身の観測/取消図2shouldを指摘。
- 決定: 一般絶対path分岐だけO_PATHで種別確認後、保持した通常FDからproc経由でread FDを開く。検索権だけの親を扱い、RelativePath経路の契約は変えない。Bと直接/Aは同じproduced_all+輸送最終flush点でsentを確定する。
- 理由・代替案: device等を本文用openで触るraceや、親の一覧読取権を新たに要求することを避ける。proc不可のとき名前を再openしない。O_PATH/procの動作はrootの原典とuid1000の隔離probeで確認済み。
- 影響: 製品のFS/所有/flush検証はT1/T3で実施する。観測主体の文言と取消図は構造担当が最小修正し、第2回独立点検へ渡す。


## D12：五つのタスクと最終検証・コミットの順序

- 背景: 利用者操作を別workへ細分割せず、共通照合・open・stream・Vue・配布受入を同じworkの5タスクとした。tasks独立第1回はT5のcommitと固定commit smokeの順序1shouldを指摘。
- 決定: T1–T4は関連検証とtaskcheck後にlocal commit、T5は結合検証/cross後に最終候補をcommitし、test工程でその固定commitの別worktree smokeを実施して結果を追記する。Web全体unitと変更に関係するRust crateのunit、配布build内typecheckは最終候補で一回にまとめる。
- 理由・代替案: スモーク前に存在しない最終commitを要求しない。技術層ごとの新しいsubworkや、同じ全体テストの二重実行、無関係crateの再buildは増やさない。
- 影響: T5のcheckboxは同タスクの結合検証と成果物が揃った時に閉じ、固定commit smokeを含む全ACの受入はtest工程の硬いゲートで判定する。製品修正なら該当タスク差分の検証/独立再点検を行う。


## D13：本文上限を候補照合・ローカル起動へ拡大しない

- 背景: T1実装途中のlookupが通常ファイルを一律256MiBで拒否し、既存SelectedFile/Stampを可読性確認に使っていた。designの256MiBはダウンロードの上限であり、元TSの候補照合・openには本文上限がないことをrootがFileAccess/FileOpenerで直接確認済み。
- 決定: lookupはmetadataと実効OSユーザーの読取権を候補として確認し、本文FDは開かない。256MiB超の通常fileもopen候補にできる。download用prepareとGETで256MiBを検証し、保持FD用Stampを作るのは上限内の通常fileのみ。GETで既存IoOwner/SelectedFileが可読性・実体を再検査する。
- 理由・代替案: 既存artifact Stampの1GiB制限を全体で緩めたり、本文上限をローカル起動の制限へ転用したりしない。rootがrustix 1.1.6のfs/at.rs::accessatとEACCESSの契約を直接読み、候補のアクセス確認が後段の認可・保持FDに代わらないことを確認した。
- 影響: designの上限表とarchitectureのlookup責務を明確化し、sparseな上限超ファイルの候補成功・download拒否・open準備成功をT1で確認する。OSでの実起動はT2。未完成コード中にrootが発見・是正した仕様の接続点であり、既存不具合の負対照としては数えない。


## D14：URIの補正を認可前に拒否し、実sourceで負対照を取る

- 背景: T1独立第1回は相対file URIの補正1should、root一次読取はraw control除去による同種の別名解釈を確認。最終server正例は関連6件成功、binaryを保存した。
- 決定: raw scheme・絶対slash・controlを先に検査する。実lookup.rsを#[path]で直接使うscratch rustc test harnessを、同じrelease依存でコンパイルして修正箇所だけを戻す負対照2件失敗、復元cmp後のlookup4件成功を確認した。コピーした別parserやmockは使わない。
- 理由・代替案: 同じprivate moduleの小修正のために全server LTOを正負で繰り返さず、実sourceの試験を再利用する。正例serverはR1前であることを隠さず記録する。
- 影響: さらにT1で予定していたprepared期限/軽量終端の410→最古破棄後404を実HTTPで検証するため、期限を前倒しするtest-only入口を加える。この新しい検証とURI修正をまとめて統合serverを一回再buildし、R2が修正差分を点検する。rawログはt1-uri-negative.log/positive.log、復元元はt1-uri-fixed-source.rs。


## D15：opener検出と2秒観測の実装境界

- 背景: T2の初稿ではPATHへのmetadata/access検査がinfo/openのasync入口で行われ、探索の未確定がbool falseへ縮退していた。rootは固定TS FileOpener.tsを再読し、DISPLAY/WAYLAND・X_OK探索・2秒・detached・suffix・argvの適用点を直接確認した。
- 決定: 起動時の一時workerでPATH探索を128要素・32KiB・5秒に制限し結果を保持する。探索中/失敗は一般unavailable、判明した不在のみfalse/未spawnのopen_unavailable。HTTP上ではFS走査をしない。起動processはnull stdioと別process groupに置く。
- 理由・代替案: Nodeの同期accessやunrefだけの所有をそのまま持ち込まず、既存Rustのowned lookup/workerを使う。取消と受付を同じmutexで順序付ける。Childはreaper一つだけが持ち、Progressだけのspawn後2秒timerが終端を一度確定する。子終了側も単調deadlineを見て、timerのスケジュール遅れで期限後の非0をfailedへ巻き戻さない。
- 影響: openは最大4枠を維持。観測timerも最大4の一時的なもの、探索workerは起動時1個で、追加のopen枠・常駐polling engineは作らない。timer作成失敗はunknownのままreap継続。公開HTTPは受付から2秒、子の観測はspawnから2秒の別時計。実装と境界試験はT2で検証中であり、まだ受入済みとはしない。


## D16：探索上限で判定を打ち切った結果を「不在」にしない

- 背景: T2独立第1回はPATH探索の上限到達時に不在と未確定を区別しない1should。rootは修正前にCLI reportを記録した。
- 決定: 32KiB超・128要素を越えて未探索が残る場合・期限切れは一般unavailableへ保ち、最後まで検査した不在だけをfalse/open_unavailableとする。実製品が呼ぶ小さい探索helperを分離し、同じsourceを直接使う負対照と正例で確かめる。
- 理由・代替案: 上限を全体で緩めたり、実際に存在するか未確認の状態でダウンロードへ切り替えたりしない。sourceをコピーした別実装やmockを証拠にしない。
- 影響: R1前server正例を保存し、時計の境界試験の追加と同修正をまとめた最終統合buildを行う。以降compile中はtestsもsource凍結し、無駄なserver LTOの反復を避ける。R2で修正差分を独立再確認する。


## D17：T3のIO保持と物理収束の通知を既存部品へ補う

- 背景: T3は対象/直接B、A中継、HTTP/mux境界の3担当でファイルを分ける。rootが既存IoOwnerとMuxStream/driverを直接確認し、callerのreply/drop、Shared.close、retiredのfalseは実IO収束の証明にならないことを確認した。
- 決定: IoOwnerのjobにopaque keepaliveを渡せる小拡張を加え、実OS処理と後始末、Active/Pending枠返却の後までdownload permit/ownerを保持する。既存artifactはNone経路のまま、coreからserver/PTY型への依存は作らない。Muxは実reader/writer joinとflow/meta/control破棄後のphysical_joinedをwatchで伝え、retired false時もB fence/slotを実drainまで保持する。
- 理由・代替案: IOエンジンや新しいSSH実装を作らず、既存PhysicalWrite callbackをHTTP GuardとB muxで共有する。取消/失効時はguardのwakerを起こす。run_ended/WS cancellation/auth invalidations/actor ended、AのPin::endedを使い、監視はguard終了で閉じる。
- 影響: 同じT3の中でshared guard・厳格JSON/attachment validatorを早期共有し、cargoは主担当一つに集約。統合途中は既存release targetのcargo check --release --lockedで型を確認し、checkを試験件数に含めない。全sourceとtests凍結後のrelease test、taskcheckと最終配布受入は別に通す。


## D18：公開downloadのFetch Metadata検査を直接/Aで揃える

- 背景: T3独立R1はAのSec-Fetch-Site未検査1should。対象担当からdirect側がnoneも許容していると報告があり、rootがdesign149のsame-origin限定との不一致を確認した。
- 決定: 両公開GETとも、存在時は唯一same-originだけを許す。cross-site/same-site/none・重複・不正値はID消費前に拒否。不在は通常cookieと現行所有・一回IDで扱う。通常の同origin anchorを導線とし、URL直接入力を新たな対応範囲にしない。
- 理由・代替案: Aだけを緩めず、仕様の同じ公開境界を統一する。実A/B/HTTP依存の負対照を取り、不自然なmock/検査のためだけの構造抽出をしない。
- 影響: 新しい同testsを追加した状態でA検査未実装/direct none許容の修正前実integrationを一回buildして失敗を確認、最小修正とsource復元cmp後のpositiveを一回buildする。R2は修正sourceに掛け、source/testsはcompile開始後凍結する。

## D19：Bの書き込みで同じ認証所有gateを再取得しない

- 背景: 初回の実B/A mux試験が停止した。rootがAuthServiceのwith_current_session_owner/verify_session、Actorのwith_attachment/current、GuardedIoとOwnedIoを直接確認し、認証mutexとwatchの再取得を特定した。
- 決定: 専用downloadでWriteSlot登録済みのOwnedIo write/flushは、外側GuardedIoのowner gateに従う。通常チャネル・登録前・読み取りの既存検査は維持する。物理mux側のfenceも現在のactorとguardを検査し、実収束まで保持する。
- 理由・代替案: 所有検査全体を外したり、認証lockを広く変更したりしない。同じgateの内側からの再入だけを除く。型検査は成功していたため、実muxによる停止の再現と修正後の完了を証拠とする。
- 影響: B修正後/A Fetch Metadata未修正の中間binaryは30 pass / 1 failで2.32秒に終了し、B専用試験は成功した。A cross-siteの負対照も同じ実行から取得した。T3最終正例とR2は別途実施する。

## D20：T4を同じ利用操作の中で三つの所有範囲に分担する

- 背景: T3は52件の関連試験と独立点検を経てcbc33113へローカルコミットした。Sol mediumが承認済み設計と既存内部コードからT4の最小契約を整理し、rootが原典読取メモと現在のDTO・Vue接続を直接確認した。
- 決定: Terra mediumの3担当に、native候補と描画済みsnapshot、Client/APIと入力FIFO、Vue操作と親画面を分担する。編集ファイルを重ねず、候補のセル範囲・TerminalFilePort・ブラウザー設定の契約を先に合わせる。T4全体の点検・tasks/state・コミットはrootが行う。
- 理由・代替案: 別workへの細分化や汎用relay/入力エンジンの作り直しは行わない。既存の表示設定への3択追加は画面担当、元パスとコピーの制限分離はClient担当とし、TerminalPaneの二重の事前サイズ検査も同じ利用経路内で直す。
- 影響: 共有のstrict DTO処理とbrowser-local設定だけ小さい専用モジュールへ置く。描画元はnative cellsのみ、HTTP(S)の既存導線は維持する。局所unitを各担当が実行し、配布build/typecheck・Web全体unit・実Chromium/OpenSSH/TLSはT5へ集約する。

## D21：「単純なファイル名」は既存の候補規則に従う

- 背景: T4担当から、designの「単純なファイル名」が拡張子のない英単語も拾う指定か確認があった。rootは固定TSのfileLinks.ts::findPathCandidatesとrequirements AC1を再読した。
- 決定: 区切りを含む語、またはREADME.md/package.jsonのような拡張子らしい終わりを持つ語を候補にする。README単独は候補にしないが、./READMEと明示file URIは扱う。
- 理由・代替案: 原典が明示する条件を使い、普通の文章の英単語が8件の候補枠を消費する新たな推測規則を加えない。requirementsには拡張子なし単語の自動検出を追加する要求はない。
- 影響: 候補抽出の境界を局所unitで確認する。サーバーの相対パス解決やファイル名の制限を増やす変更ではない。

## D22：T5の配布物とRust unitの根拠を分けて再利用する

- 背景: T3以降のRust実装は不変で、T4はVueとunitだけを変えた。T5のWeb全体unit721件と配布buildが成功した。
- 決定: Rust unitはT3の保存binaryを同じ実装の証拠として一回だけ全件実行する。このbinaryに含まれるWeb assetは古いため、配布画面の受入には使わない。凍結した新assetからsoda/sodactlをrelease --lockedで構築し、その配布物を実Chromium/OpenSSH/TLSで検証する。
- 理由・代替案: Rustロジックが変わらない段階で同じserver testのLTOを重ねず、実際に配信したassetと生成物はブラウザー側で照合する。生ログとSHAを別々に残す。
- 影響: OSファイル読取自体を長時間ブロックさせる再現は未実施。既存のcontrolled workerによるhold/実収束試験、実TLSの低速reader・取消・WS/run/停止、独立SSHのヘッダー待ちをそれぞれの観測として扱い、同時の実syscall blockingを再現したとは記録しない。

## D23：全体unitで見つかった共通契約の二つの不整合を最小修正する

- 背景: server全unitは1411 pass / 4 fail / 15 ignored。2件は同じbinaryの単独再実行で成功し、2件はT1保存binaryでも同じ失敗だった。rootは現行HTTP・Hub・通知DTOと失敗した期待値を直接読んだ。
- 決定: T5検証の是正として、非Focus操作のwaiting_notice_idをHTTPで通知照会より前にInvalidInput拒否する。Hubの同じ既存検査を維持する。通知unitは実際のnotification_currentとlive通知のoccurred_at一致も検査するよう現行DTOへ揃える。
- 理由・代替案: zoom/splitで許されない引数が先に通知照会へ進み409となり、Hubの意図した400へ到達しない実装上の順序不備と、追加済みの時刻フィールドを期待値へ反映していない試験の不備。既存の2失敗を新機能の成功に数えたり、期待値を弱めて無視したりしない。別機能の新規実装・互換処理は追加しない。
- 影響: 5タスクの構成は維持し、T5に共通HTTPと既存2試験を追記する。製品差分を生むため、当初crossのみとしていたT5にも独立taskcheckを掛ける。修正前binary/rawを保存し、修正後は該当試験と関連HTTP範囲を同じ新binaryで検証する。配布binaryも更新し、final候補の起動・assetを確認する。通った全1430件を同じ条件で反復しない。

## D24：照合済み元パスの入力上限エラーをコピーへ救済しない

- 背景: rootはprepareFileの元パス用try/catchとAC4を直接照合し、全件照合成功後のdroppedFilePasteが8192バイト上限を超えると解決失敗に畳まれ、不要なコピーへ進むことを指摘した。
- 決定: 照合済みパスをlookupのtry/catch外へ持ち、貼付生成の上限失敗はinput_limitとして未入力で通知する。コピーを作らない。リクエストと成功logical pathが同一で、各OSパス4096バイト未満・階層255文字以下・全パス12KiB未満の3件を使って再現する。
- 理由・代替案: 実在を確認できない場合のコピーと、確認できた元パスを入力できない場合を分ける。上限を緩めたり、一部だけ貼ったり、別のコピー操作を暗黙で始めたりしない。
- 影響: 同じClient試験で修正前3コピー、修正後コピー0・入力0・input_limit通知を確認した。原本と固定source、負/正対照のrawと復元cmpを保存。C1配布候補後の実製品変更なのでWeb全unit722件/buildを更新し、Rustの共通HTTP是正と一緒にC2配布物へまとめる。C2 Webbuild終了後の負対照は17:18:53〜17:19:11で、asset生成と重複せず固定sourceへ復元した。

## D25：codingの探索追加と最終検証の境界

- 背景: 五つの利用タスクとcrossを完了し、C2でlocal8/SSH6/保持1・TLS/OpenSSHを確認した。
- 決定: codingのunplanned_lookupsは5件と記録する。実装アンカーに不足した探索は、muxの実driver join、認証/actorのgate再入、表示設定コンポーネントの所在、既存local TUI失敗、既存通知時刻の期待値の五つ。通常のアンカー内の読解・fixture同期・既に特定済みのprepareFile読解は加算しない。
- 理由・代替案: sourceの読取回数や全rg回数を件数にせず、アンカーが足りず新しい境界を探索した事象に限定する。追加先と理由はD17/D19/D20/D23に残す。
- 影響: T5をlocal commit後、固定commitを別worktreeで起動smokeし、全unitを反復しない。再受入入口は登録するが、実行済みのfull smokeを重ねず限定した実startupをaidev smokeで確認する。最後は実装していないfresh contextで差分全体を点検する。

## D26：最終レビューの候補とディレクトリ権限の二点を修正する

- 背景: fresh final第1回はmust0/should2。数字だけの区切り付きパスが抽出されず、最終ディレクトリのread/search権限も検査されていなかった。C2の成功結果ではこの二点を受け入れられない。
- 決定: 区切り付き候補は英字を必須にせず、区切りなしの拡張子候補には従来の英字/非ASCII条件を残す。lookup共通入口で通常ファイルは実効ユーザーのR_OK、ディレクトリはR_OK|X_OKを検査し、resolve・prepare・open再照合とURIのみの元パスに同じ条件を適用する。ディレクトリの検索権を通常ファイルの実行拒否と混同しない。
- 理由・代替案: AC1/AC3/AC4とD21を満たす最小修正であり、version文字列の候補化、mode bitsだけによる権限推定、ディレクトリの再帰取得は追加しない。二つの編集範囲はTS候補/ブラウザー試験とRust lookup/unitに分離してTerra mediumへ委譲する。
- 影響: codingへ差し戻しtest承認も取り消した。修正前の実製品ソースを使う負対照・復元cmp・修正後の局所試験を保存し、凍結したWeb buildを含むC3配布物で関連経路と固定commit smokeを確認する。T1/T4のtaskcheckは既に各2回で上限のため増やさず、修正差分の独立点検とcross、最終第2回でこの二点を確認する。既に成功した無関係の全体Rust試験は反復しない。
