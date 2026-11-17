# テスト結果: current task SDK / 作者 / served browser（coding中）

## T1: Rust SDK current helper
current SDK49 unique passed/0failed/0ignored（既存40＋task stream9）。t1/primary.log。all-targets clippy -D warnings（t1/clippy.log）/global fmt pass。Core strict DTOの再exportと16KiB request/32KiB reply、prepare選択kind/path、既知task ID対応、固定kinds、current status/error/nullable/追加key、CallOptions、未告知methodの送信前拒否、sent timeout→OutcomeUnknown/no retryを実SDK Session/duplexストリームで検証した。mock transport成功をreal Authority/Hub/GUI/PTYの証明には使わない。

6負対照はt1/negative.jsonとraw logs。known task ID、selected kind、selected path、request予算、未告知method、自動start再送を一箇所ずつ変異。全てactual rebuild/named FAILED/nonzero、finallyでsource byte/SHA完全復元。変異中の別edit/build/review無し。request budgetと未告知の変異は10秒CallOptionsで実送信後unknownになるため、正しい送信前拒否testで落ちる。sent start再送変異は実2requestを検出する。再実行やvariant入力の個数をunique testへ加算しない。

## 失敗の証跡
初回testコンパイルではjson!内にメソッド呼出式を括弧無しで書いたmacro構文誤りを修正した。製品挙動の失敗ではなくcompile試行で、合格・負対照の件数に入れない。toolの生出力からの抜粋：
```text
$ cargo test -p sodashitsu-extension-sdk --test tasks -- --nocapture
error: no rules expected `.`
  --> crates/extension-sdk/tests/tasks.rs:38:179
   |
38 | ...ss","methods":["ext.features","ext.panes"].into_iter().chain(methods.iter().copied()).collect::<Vec<_>>(),"events":["ext.hello","...
   |                                              ^ no rules expected this token in macro call
   |
   = note: while trying to match end of macro

error: could not compile `sodashitsu-extension-sdk` (test "tasks") due to 1 previous error
```
負対照の各named failure全文はt1/*.logに保持した。t1/initial.logの8passedにkinds追加後のcurrent9を重複加算しない。

## 未検証の穴
T2 Node helper/type、T3 actual作者form/stdio、T4 actual server/current GUI/served Vue/private PATH fake CLI、親全結合/外部committed smoke/cross/fresh finalは未完了。他OS/正式性能/operator/task.prompt/desktopは上位へ残す。

## T2: Node SDK current helper
Node26 full SDK64 unique passed/0failed/0cancelled/0skipped（既存53＋task11）。t2/primary.log。actual native codec peerはソース不変更の既存release binaryを明示絶対pathで使用。TypeScript strict/noEmit compileはt2/types.log。Node24で同じtestを再実行して合格数を増やすことはしない。現03のunit uniqueはRust49＋Node64＝113。既存回帰も言語ごとの別testであり、各suite再実行を加算しない。

実Node Session/streamで5methods、input snapshotとcaller変更、getter/proxy不実行、shape/UUID/path/kind/size、Core同じstate/null/error/save/cancel、ordered kinds、32KiB reply、immutable result、timeout/abort→unknown、business code/redacted diagnostics/no retryを確認。Statusのcleanup=true/effect=none/failedも正確に保持する。SDK streamはactual認可/PTY/GUIを証明せずT3/T4/親へ残す。

9論理負対照（t2/negative.jsonと各raw）: knownID/kind/path、bounded input clone前のaccessor不実行、request16KiB、cancel state、未告知method、start自動再送、kinds固定順。全てactual Node読込/named not ok/nonzero、finally source byte/SHA完全復元。変異中の他edit/build/review無し。

初回input-snapshot変異は10秒のtestTimeout/cancelled1となったため、有効な負対照数から除外しt2/input-snapshot-timeout-initial.logに保持。getter観測を先に置いて直後にreads=0を検査し、invalid inputにも40ms CallOptionsを渡すfixtureへ改めた。同じclone guardの変異はreads1対0でnamed assertion failure（input-snapshot.log）、request予算だけの変異もInvalidInput対OutcomeUnknownでnamed assertion failure（request-budget.log）を確認。test runner timeoutを成功証拠へ混ぜない。

## T3: actual Rust/Node static作者例
current actual例process5シナリオ×2言語＝10 unique passed（t3/primary-current.log）、all-targets clippy -D warnings（clippy-current.log）/global fmt/Node syntax/Python AST pass。SDK source不変更なのでT1の49とT2の64を再実行せず利用し、現03は113＋10＝123 unique。初回8casesや復元後8cases、修正途中のR2にあるpassを重複加算しない。共通task.htmlはstatic native formでscript-html権限不要。Rustはtemplateを一回走査して置換文字列中のliteral markerを展開しない。

実SDKを使うauthor executable自身にprivate stdioで、own view→main/explicit project、種類の明示選択/選択無しdefault、prepare確認前非起動、入力reset/準備cancel、新しい依頼への明示入力、start→手動status、既知ID保持、同対象の無関係pane通知で再render無し、old display version/入力generation拒否、project変更中の遅い準備を旧faceへ限定、実SDK10秒timeout後のstart非再送、取消timeout→手動status ReadyでもStart抑止/明示再取消→Cancelled、未告知非作用を確認。5kind availabilityはstdio fixture値で、actual CLI/providerの証拠ではない。native DOM/keyboard/focus/wheel/pasteはT4/親へ残す。

12論理変異のraw log/negative.json: 各言語confirmation、display version、入力generation、completionの対象、known ID保持、start一回。Rustは変異ごとactual build、Nodeはsyntax確認後actual新process、選択したnamed scenarioのFAILED/非zero/Assertionを確認しfinally source byte/SHA完全復元。復元後にRust例を再buildし8casesを再確認したrawはprimary-restored.logへ保持。変異中の別edit/build/review無し。

R1独立点検must1の取消未確定Startは、追加cancel-lossで両言語の修正前named FAILEDをrust-cancel-before.log/node-cancel-before.logへ保存後に修正。これを2論理保護としT3負対照は14、現03はT1 6＋T2 9＋T3 14＝29。取消intentと応答待ちを分けた新しい規則はR2で独立再点検0。修正途中のRust取消ボタンがstatus後もdisabledなfailureはprimary-r2.logへ保持し、同じ規則のrender条件を直した。全10casesとclippyが最後に通った。

実装中のcompile試行はstring pattern直後に空白無しのifと、apps/artifactsの別Id型比較を直した。どちらも機能testの合格数へ混ぜない。clippy-initial.logのValue/String比較は、Stringの世代を数値へ変える誤修正を避け、as_strで厳密に照合する形へ修正した。raw compile失敗の完全logは残っていないため、再現済みのunit/negative証拠だとは扱わない。

作者例は現在own mainまたはnon-band viewの先頭一面を選ぶ。複数を同時に表示する例ではない。面/明示project変更は別local generationになり、古いTask IDは最大8件の最後に確認した結果として保持する。開始/cancelのunknownを受付取消/rollbackと断定せず、自動retry/自動poll/既存PTY入力を行わない。外部provider/servedbrowserの結合はまだT4/親の未検証穴。

## T4: actual provider / native PTY / served Vue
current web308 unique passed（t4/web-unit.log）、actual Rust/Node task matrix4 passed（browser-current.log）、共通frame13 passed（browser-frames-current.log）、既存Rust/Node app2＋artifact2 passed（browser-apps-current.log/browser-artifacts-current.log）。Browser合計21は各case一回だけ数え、修正確認のfiltered実行や旧version/初回failureを足さない。現03のuniqueはSDK113＋作者10＋web308＋browser21＝452。Runner skip/ignored無し、前段のdid not run/No tests foundを成功へ数えない。

実current Entry/Controller/Authority/WS同session grant/served Vueからmainと追加viewのformを操作し、prepare前非起動→取消非起動→新規確認→start→actual private fake CLI/native PTY→手動statusを確認。kindはcodex/agyを明示選択し、5候補はprivate PATHのfake実行体だけ。server子processにはprivate HOME/PATH/LANGだけを渡して実env/実モデル/実資格情報へ接続しない。Node実行体は絶対パスで指定した。

画面の判定はDOM/ブラウザ自身の送信frames。native selectの矢印とEnter確定、Tab/Enter/Space、clipboard/paste/wheel、Escapeでcurrent見出し復帰と既存PTY非漏洩を確認。実CLIは初期argv/snapshot/project cwd/TTY/private HOME/秘密env無しをboolだけ記録し、TTY DOMに検証markerを出す。prepare後に同fileを書き替えても旧snapshotを渡し、shell metacharがlauncherで実行されないこともprivate sentinel不在で確認。

遅い表示はactual HTTP応答をroute.fetchで取得して一時保持し、外の端末へfocusを移してから同じ実応答を解放した。JSON成功/GUI grant/frame-readyを捏造しない。DOM反映後もfocus不変、collapse/expandでも依頼を再実行せず、view削除後のmainも別の現在instanceとして動作。通常server再起動で保存済みpane UUIDを維持し、agentを再実行しない。無許可の両実作者はmethod未告知のままdisabled/ペイン1/process無し。

Web build/vue-tsc、現在bundleをembedしたrelease server、shell syntax pass。Source API/SDK/Backend不変更のsuiteはT1〜T3/02の成功を再利用し全体を二重実行しない。共有keyboard producerの変更を理由としてweb全308と関連browser21を実行した。

### 失敗・負対照と完全復元
- browser-initial.logはnative select popupをEnterで確定する前に値を読んだtest前提の失敗。実screenshot/DOMで開いたpopupのcodex highlightと未確定valueを確認し、testへEnterを足した。product修正の負対照にしない。browser-rust-r2.logのNo tests foundも件数に含めない。
- browser-rust-r3.logの実form Escape失敗から、entry-staticにproducerが無いことを一次source確認。追加static回帰も修正前にnamed FAILED（browser-static-before.log）を保持し、その後trusted Escape→既存Bridge/Hostを実装。
- .isTrustedを一箇所外してweb bundleと実serverを再buildし、synthetic Escapeがnative入力からfocusを奪ってnamed FAILED（browser-static-untrusted-negative.log）。負対照はこの2論理保護とし、現03はT1 6＋T2 9＋T3 14＋T4 2＝31。
- 変異中の他edit/build/review無し。finallyでsourceとtracked bundleのbyte/SHA完全復元（static-negative.json）。その後build-web-restored.log/build-server-restored.logでgenerated serverも正常sourceから再buildし、全matrix/frameを確認した。初回失敗/変異logは成功で上書きしていない。
- Playwrightログはまず/tmpのmode600へ保存し、fixture auth43文字とartifact bearerを検出した場合だけ伏せるwrapperでRepoへ写した。今回の各jsonはredactions=0。Cookie/URLを含む原失敗をそのまま公開する運用にはしない。

他OS/正式資源比較/operator/task.prompt/desktopと上位T8〜T13は未完了。子の外部committed恒久smoke/cross/fresh final、親全結合受入は後工程へ残す。
