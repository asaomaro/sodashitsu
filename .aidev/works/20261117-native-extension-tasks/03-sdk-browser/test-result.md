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
