# テスト結果: current PJファイルVue consumer

## T1: strict DTO / bounded current transport
Files codec9、Client69（新file transport8を含む）、既存Apps9の87 unique passed/0failed/ignored、typecheck pass（t1/positive.log/typecheck-positive.log）。fileの実provider/DOMの証明ではなく、native contractを消費するcodec/transportの単独test。Node26/Vitest actual transform/新workerを使い、request6shape/mandatory nullable/UTF8 byte/path管理名/unique byte order/search fields/actual WebCrypto SHA256、error status/code、large escaped text、response ID/path/mode/connection世代と取消、saveの5xx/不正成功/失われた応答のunknown/no replayを検証した。共有Client.httpとApps既定の関連回帰も含む。

10 logical guardを一箇所ずつ変異し、各actual module transform/new processで1 named FAILED/nonzero、finally source byte/SHA exact復元（t1/negative.json/各raw）。読込hash/decoded text/exact fields/一覧byte順/非同期hash後世代/save不正DTO不確定/小error本文/cumulative本文/save5xx不確定/error status-code。unfinished stream testはcancel flagをmicrotask境界で直接assertし、finally制御streamを閉じて実requestをsettleする。process/test timeoutや未処理rejectionをnegativeとして数えない。復元後正常sourceの実行/typecheckはrestored.log/typecheck-restored.log。

初回はClient新testでProtocolError importを落とし、3caseがReferenceError/3unhandled rejectionで失敗（t1/initial.log/typecheck-tests.log）。test import修正後87pass/0unhandled（import-fixed.log）。失敗/filtered/再実行を加算しない。bundle/served DOMは未接続なのでT1で受入せずT4/T5へ残す。

## 未検証の穴
T2 scope/explorer owner、T3 document/draft/save owner、T4 modal/dirty/keyboard/focus/PTY input、T5 actual FS/API/served DOM/恒久smoke、子cross/外部committed smoke/fresh final、親全結合は未完了。Git/remote/operator/task.prompt/desktop/CLI-TUI/残Vueと上位全機能、他OS/正式性能も未完了として継続する。

## T2: current readonly explorer owner
新owner12 case（t2/initial.log/positive.log）がpass、T1関連と合わせた復元後4fileは99 unique（T1の87+新12）で検証する。typecheck pass。actual transport/DOMの証明ではなく、checked T1 transportに依存するowner単独fixture。explicit PJ/非表示・未設定時IO無し、scopeとworkspace/projectの一致、same focus/別PJ不変、毎publicationのPJ ABA/削除/接続世代、one actual promise＋latest intent一つ、cancel/actual settlement/dispose、immutable bounded results、fixed error/no retryとquery/path/modeの対応を確認。owner自身はDOM/focusを操作しない。

7 logical guardの一箇所変異（current predicate/one owned read/scope-context/every publication/fixed failures/retained result bound/cancel validity）でnew process/実transformの1 named FAILED/nonzero、finally exact復元をt2/negative.json/各rawへ保存。failed assertionでもafterEachがtest barrierをreleaseしactual promiseをsettleするため、時間超過をnegativeへ混ぜない。復元後99とtypecheckはt2/restored.log/typecheck-restored.log。

Appの実state hookからobserveを呼ぶ接続、draft/saveとのbinding、modal/served DOMはまだT3〜5/親で未検証。T2のsource fixture injectionでactual WSやproviderの証拠を作らない。T2初回の機能/typecheck失敗は発生していない。

## T3: draft / once-save / manual status owner
新20 case、T1/T2と合わせた5file119 unique passed、typecheck pass（t3/restored.log/typecheck-restored.log）。一つのdraftとknown resultだけを保持し、送信前lease喪失と送信後不確定を分離、spent documentの再送禁止、manual statusの単調性、savedの実SHA/path照合、cleanup失敗の保持、新ticket readback一回/外部更新の明示選択、late read/editrevision、閉鎖後のresult保持、actual promise settlement/disposeを検証した。T1 checked transportに依存する単独fixtureであり、actual FS/API/DOMの証明ではない。

12 logical guard一箇所変異→fresh Vitest process/actual transform→named FAILED/nonzero→finally source bytes/SHA exact復元（t3/negative.jsonと各negative.log）。savedText baselineとedit revisionの2 guardは、保存確認後readback失敗でも保存済み本文をdirty扱いせず、後の編集を保存済み扱いしない回帰を検出する。失敗assertでもafterEachでbarrierを解放し、timeout/未処理rejectionをnegativeに数えない。復元SHA 79a4576743b8d773772fccf66e80b386825ea310e5d3cceaaf40f1b3ffd00848。初回機能/typecheck失敗無し。画面binding/dirty modal/actual providerはT4/T5へ残す。

T3独立点検R1 should1: check予約直後disposeでもmicrotaskが新statusを開始した。開始時disposed検査を追加し、新回帰1caseを修正前guard除去→actual transform/named FAILED/nonzero→exact復元で確認（dispose-status-negative.log/json）。修正後union120 unique、typecheckはreview-fixed.log/typecheck-review-fixed.log。T3は21新case/13 logical negatives。

## T4: native modal / App ownership / served input boundary
実Vue component/ownersをVite compileする単独DOM9caseと、served Appの実login/workspace/PTYを使う未設定PJ導線1case、計10case passed（t4/browser-focus-fixed.log）。前者のfake transportはprovider/認可/FSの受入ではない。private child HOME/PATH/state/PJ/port、headless browser、current embedded app.jsとweb/dist byte一致を確認するharnessを使う。native navigation/literal escaped snippets、dirty read/refresh/Escape取消初期focus、通常改行/selection/paste/key/wheelの非伝播、Tab循環、Ctrl/Cmd+S単送信、manual status/fresh ticket、unknown追跡終了の別確認、外部更新選択、PJ喪失draft保持、late close非採用/生存fallbackfocus、390px到達性を検証する。Root raw Source publication→observe/syncとmanagementOpen/chooseのfocus guard、beforeunloadのdirty guardを結線した。

初回DOMは8pass/2fail（t4/browser-initial.log）。検索selectのlabel textにoptionが含まれるexact-label失敗は明示for/idで解消。dirty確認でv-ifにより元openerを破棄したfocus不具合はv-show/inertへ修正。後者は修正前guardへの単独変異（live-opener-negative.log）でもnamed FAILED、actual Vite fixture compile/new process後finally source exact復元を確認。ほかdirty確認/取消初期focus/key隔離/wheel隔離/保存中readonly/snippet plaintext/closefallbackの計8 logical negatives、全て1 named FAILED/nonzero（t4/negative.json/各raw）。process/test timeoutをnegativeに含めない。source SHA af9e1fdb2992eec70e26dd65476c1ad44d4b7a6e33638990c9c7527cca4fe794。Main bundleは正常版をbuild→server releaseをrebuild、fixture変異は毎processのVite compile出力だけをbrowserに注入しserved bundleを変異証明へ流用しない。

初回fixture typecheckではskippedをbooleanにした不整合を検出（typecheck-tests.log）。DTOのskipped:numberへfixture修正しpass（typecheck-fixture-fixed.log/build-focus-fixed.log）。actual fileFS/API/App/WS ABA/dirty beforeunloadの全結合はT5/親へ残す。復元後DOM/typecheck/unit全体はbrowser-restored.log/typecheck-restored.log/unit-all.log。

T4 R1 should3はIME guard、本文検索の行移動、既知document_id表示の不足。composition状態/isComposing/keyCodeで保存・closeを抑止し、検索の行はcurrent read採用後のみDOM textareaの正規化済みvalueを使ってselection/scrollへ反映（CRLF対応）、focusは検索結果へ維持する。結果欄へ実IDをplaintext表示。確認取消は仕様どおり元textareaへ戻し、同じDOM/undo対象の保持もassertした。新DOM3caseで計13 unique passed（browser-review-fixed.log）。7新logical guard＋既存live-openerの新版再検出の計8 actual fixture compile/named FAILED/nonzero/exact復元（review-negative.json/各raw）。初回8guardと重複除外してT4は15 logical negatives。復元SHA 0dcc2ebd9b0de071fee88be0e9d9b5fff52fa665542c675915fd5f05870f0438。復元後browser/typecheckはbrowser-review-restored.log/typecheck-review-restored.log。単体358はproduct owner不変更なので理由なく再実行しない。

## T5 実結合の途中結果 / 失敗の記録
初回実FS/API/served App7caseは4pass/3fail（t5/browser-initial.log）。actual検索結果buttonを待機中disabledにしてfocusを外すproduct問題を検出し、aria-disabled＋既存current/readable guardで起点DOMのfocusを保持するよう修正した。beforeunloadの実確認は表示されたが、取消後もpage.reloadで成立しないnavigationを待ち続けtest timeoutになった。location.reloadのbrowser intentからpromptを観測し、取消後DOMでdraftを確認する形に修正した。known receiptの再表示時に未確定保存で一覧buttonが意図どおり無効なのにenabledを待つtest仮定も修正した。guardを弱めて通していない。

focus修正後の検証をserver build完了前に始めた順序誤りで、7case中4caseはharnessのembedded app.js byte不一致で停止、ビルド完了後の3caseだけ通過（t5/browser-focus-fixed.log）。この実行を受入やnegativeに数えずrawを保持する。ビルド完了後に全7caseを再検証する。

T5正常版の実結合7case pass（browser-build-settled.log）、新aria-disabled無操作caseを含むUI14＋実結合7の21 unique browser pass（browser-positive.log）。実明示PJ設定からfolder/検索/行表示/read/edit/saveと実mode維持、新ticketで次保存、外部変更競合、実受付済みsave応答abort→unknown/manualstatus/no replay、実PJ変更・往復/解除とold draft、遅いread応答/閉鎖/現在focus、実beforeunload取消、close後known receiptを検証。API/setupの別要求は前提作成に限り、画面の合否は実browser DOM/自身requests/framesで判定した。fixture serverはprivate HOME/PATH/cwd/state/PJ/port、実model/資格情報は使わない。

4 logical guardsを単独変異し、web build完了→server release build完了→embedded bundle byte一致→actual browserで1 named FAILED/nonzero→source＋全tracked bundle exact復元→最後に正常版を再buildした（t5/negative.json/各*-negative.log/各build log）。検索結果の待機focus/current rawpublication/beforeunload/aria-disabled無操作。初回のfocus不具合も同じ修正前disabledへの実buildで失敗を確認。compile/test/process timeoutや不一致harnessをnegativeに数えない。復元後21/typecheckと関連app/display/terminal回帰は別rawへ記録する。

恒久--filesは既存Core/provider/HTTP/actual binaryに加えcurrent served browser21を起動する。既存configの--files行を使い、新しい見せかけの入口は増やさない。子と親のcommitted独立target smoke/fresh finalはまだ未実施。

T5独立点検R1 should1: unavailable時のrefreshでdirty確認を開く抜け。開始時available guardを追加し、新DOM1caseの修正前guard除去でfresh Vite fixture compile/1 named FAILED/nonzero/exact復元（unavailable-refresh-negative.log/json）。T5 logical negativeは計5、03-ui全体は50。復元後の全browser22とtypecheckはreview-fixedのrawへ記録する。関連App/native terminal+Unicode/IME/clipboard/narrow/display identity/focusの3caseはprivate HOME/PATH/cwd/Chrome toolcacheでpass（related-browser.log）。重複除外で03-uiはunit358＋browser25（新22＋関連3）=383 uniqueを予定し、実行完了まで確定しない。

T5修正後は正常bundle/server build完了後の全22 browserがpass（browser-review-fixed.log）。buildのvue-tscもpass。全UI重複除外はunit358＋browser25=383 unique（ignored/failed0、前述の履歴failと変異は別単位）。server/Coreの再利用suiteをこの分母へ重ねない。

## 子単独testの確定範囲
- Unit358 unique: t4/unit-all.log（T1〜T3追加は最後のT3修正後まで含む、T4/T5はowner変更無し）。
- Browser25 unique: T5最終22（UI単独15＋actualprivateFS/API/servedVue7）＋関連App/realterminal/display3。typecheck/build/server build/shell syntax/asset一致も通過。
- Logical negatives50: T1 10/T2 7/T3 13/T4 15/T5 5。異なるrunner/再実行/同guardの新版再検出で分母を増やさない。rawとexact復元の根拠は各t1〜t5。
- Cross R1指摘0、taskcheck5task/計5指摘は修正・再点検済み。fresh final/committed外部smokeは次に実施する。

## 受け入れ基準とこの子の証拠
| AC | この子で確認した範囲 |
|---|---|
| AC1 | explicit current workspace/PJ・rawpublication/ABA・lease・実session API・古いdraft保存抑止（T1/T2/T3/T5） |
| AC2 | strict byte/path/DTO/hash/budgetsとproducer固定errorの直接消費（T1）。実FS逸脱/特殊file防護の全体受入は01/02と親へ |
| AC3 | native list/folder/name/text/line/limited/skippedのconsumer、有限one-read/latest-intentとdispose（T1/T2/T4/T5） |
| AC4 | once document/save/manual status/monotonic receipt/newticket/外部更新と実競合/lost response（T3/T5） |
| AC5 | 世代失効/cancel/actualpromise settlement/closed result/HTTPabort/manualstatus/秘密非露出fixture（T1〜T5）。blockingIO/shutdown/restartの最終結合は親へ |
| AC6 | 実privateFS/currentAPI/servedVueの一覧→検索→閲覧→編集→保存/競合とlate/dirty（T5 actual7） |
| AC7 | guard変異/復元/関連回帰/taskcheck/cross。committed外部smoke/fresh finalは後続test/reviewで確定 |
| AC-I1 | native dialogとcurrent opener、Escape/dirty確認、検索path/行の表示（T4/T5） |
| AC-I2 | draft/単送信/unknown保持/明示再読込・破棄/閉鎖確認と再確認（T3〜T5） |
| AC-I3 | Tab/Enter/IME/Ctrl-Cmd-S/通常改行・選択・貼付非阻害、readonly/無効動作のguard（T4/T5） |
| AC-I4 | 初期heading/取消textarea/currentopener/fallback、実待機focus保持とlate read非採用（T2〜T5） |
| AC-I5 | modalのkeyboard/wheel/paste非伝播、Root managementOpen/PTY入力guard/choose focus、実browser自身frameの入力非再送（T4/T5/関連回帰） |

## 未検証の穴（現在）
この子の単独consumer検証は上表まで。01-core/02-runtimeを含む親の全12AC最終結合、committed外部恒久smoke、独立fresh finalはまだ受理していない。Git/create-rename-delete/remote/operator/task.prompt/desktop/TUI-CLI/全Vue残機能、Windows/macOS正式受入/正式資源比較/配布更新は上位へ残す。既存の「未検証の穴」節のT1〜T5途中記録は履歴であり、本節が現在値。

外部smokeの初回preflightは完全commit IDの指定誤りでgit switch exit128になり、smokeやconfig一時変更の前に停止した。rootのgit rev-parse HEADで実完全ID5519998da3f89a0aa0f89caaf99a45bdb1a96589を取得して再実行した。前者は受入/negativeへ数えない。

```text
subprocess.CalledProcessError: Command '['git', 'switch', '--detach', '5519998dc9a26f4fb39918d99946a3b5145aa2e4']' returned non-zero exit status 128.
```

## 起動確認（committed外部target）
実commit5519998da3f89a0aa0f89caaf99a45bdb1a96589をtracked cleanな外部worktreeへcheckoutし、独立target＋private HOME/PATH/cwd/state/PJ/portsでaidev smokeを実行。恒久--files（Core34/provider36/HTTP-stop1/API7/実binary/servedbrowser22）とproduction--server（HTTP/WS/TLS）がGO、exit0。重複するproducer/既存browserは383uniqueへ加算しない。外部tree trackedclean、config26入口を一時差替え後exactbytes復元、SHA021d8c2d8686c265f36304dd1b24c0d4983446dd94450d97492b378cd8b93edb一致（external-env.json）。raw全体はexternal-ui-smoke.log。

```text
[15/22] tests/files-ui.spec.ts:40:1 › late read after close never reopens the editor or steals focus and a removed opener uses the live fallback
[16/22] tests/files-ui.spec.ts:43:1 › narrow file dialog keeps dirty confirmation reachable without horizontal overflow
[17/22] tests/files-ui.spec.ts:46:1 › served App missing-project dialog blocks PTY input and restores the file opener
[18/22] tests/files-ui.spec.ts:50:1 › IME composition never saves or exits the editor before committed input
[19/22] tests/files-ui.spec.ts:53:1 › selected content-search line is revealed without moving focus from the chosen result
[20/22] tests/files-ui.spec.ts:56:1 › uncertain save displays its exact known document ID for manual receipt lookup
[21/22] tests/files-ui.spec.ts:60:1 › aria-disabled navigation remains focusable but does not issue another directory request
[22/22] tests/files-ui.spec.ts:63:1 › unavailable refresh never opens a discard prompt for the preserved old draft
  22 passed (22.2s)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
smoke: pass (exit 0, 2 本)
```

子consumer testは383 unique passed/0failed/0ignored、50 logical negatives/exact復元、型/ビルド/関連回帰/cross/committed外部smokeを確認した。親全結合とfresh final、上位の残機能/他OS/正式性能の受入は本記録だけでは行わない。

## 子reviewの着地
383 unique/50 logical negatives、全5task local commit、cross/fresh final指摘0、committed5519998の独立target恒久--files/production--serverがGO。03-uiのconsumer範囲を受理する。親requirementsの全12ACを本子だけで完了にはせず、01/02のFS/Source/IO/shutdown/restartと組み合わせた親統合test/reviewへ戻す。上位未完了の機能・他OS/正式性能は継続する。
