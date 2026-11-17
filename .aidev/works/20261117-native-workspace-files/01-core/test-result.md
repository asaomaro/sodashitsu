# テスト結果: current PJ file Core

## T1: project directory policy / same-descriptor names / nlink
`cargo test --locked -p sodashitsu-persist --features test-support` は62 unique passed/0failed/0ignored（既存56＋新6、unit26/integration34/doc2、t1/primary.log）。復元後はnew6だけを実rebuildしてpass（restored.log）、all-targets clippy -D warningsとglobal fmt成功。再実行や各guard変異を62へ重複加算しない。

private default/currentUID/forbidden022、project opt-inによる0770 directoryの非chmod、child policy継承とcurrent mode再検査、owner/invalidpolicy、literal非UTF8名保持・件数/bytes/softcutoff・独立listing位置、NOFOLLOW link/FIFO metadata・hardlink2、root置換後のstale parent拒否をactual FS/Contextで確認。名前から内容を読む権限を作らず、Context-borrowed handle/rawFD非公開/new unsafe無し。

8論理保護の負対照をt1/negative.jsonと各rawへ保存: private mode default、child policy継承、明示owner、metadata NOFOLLOW、listing count、softcutoff、links値、current parent identity。各一箇所変更ごとactual Cargo rebuild→対象named FAILED/nonzero→finally source byte/SHA完全復元。変異中の他edit/build/review無し。最後に正常sourceから再buildし6caseを再確認。compile失敗は有効負対照に数えない。

初回にDirectoryPolicy.checkのprivate範囲と未作成tests moduleでcompile/fmt失敗（initial.logはtoolからの抜粋で完全rawではない）。その後Metadata.links追加でlock.rs内の既存test fixtureの欠落がcompilerにより判明し、singlelink値1を明示した（compile-metadata.logにraw）。どちらも機能合格/有効negativeへ加算しない。private parentや既存atomicモードの契約を緩めていない。

## 未検証の穴
T2元mode atomic prepare/T3 DTO/T4 actual Core FSは未実装。actual auth/Source PJepoch/owned scheduler/HTTP/served Vueは02/03/親へ残す。このT1だけで親ACを受入しない。Git/remote/operator/desktop/上位全機能、他OS/正式性能は未完了。

## T2: explicit ordinary file mode
全persist65 unique passed/0failed/0ignored（T1の62＋新project_atomic3、t2/primary.log）。復元後new3を正常sourceから再buildしてpass、all-targets clippy -D warnings/global fmt/全workspace all-targets consumer compile成功（restored.log/clippy.log/consumers.log）。既存62の再実行を65へ別加算しない。

private prepare0600、explicit0755をactual rename後も維持、0770 parent非chmod、特殊/未知bitsをtemp作成前に拒否、predicate拒否時の元bytes/mode/no replacement/cleanupを確認。ordinary mode指定は認可/owned file判定ではなく、T4/02で対象を確認する。

3論理負対照（default0600 forwarding/explicit chmod/special-bit guard）はactual rebuild/named FAILED/nonzeroとsource byte/SHA完全復元をt2/negative.json/rawへ記録。変異中の他edit/build/review無し。T1と合わせ11論理保護。新規失敗やskipは無し。

## T3: current file values / strict DTO / opaque ticket
最終sourceはvalues16＋非Deserialize compile-fail2＝18 unique passed/0failed/0ignored（t3/shape-r2.log）。all-targets clippy -D warnings/global fmt成功。source不変更のpersist65はT2結果を利用、現01 unionは83。旧14/16や修正再実行を別加算しない。small16KiB/large3MiB+16KiBで4096quote pathと512KiBの6倍escape本文を実encode/parseした（親D3）。

6request/strict unknown・missing・duplicate/UUID/rootとfile path/管理領域/UTF8 byte・NUL/expiry/nullable/state/effect/cleanup/version、read text SHA対応、有限ordered unique一覧/検索match/paired nullable、redacted debug、opaque ProjectSpec/ReadTicketのDeserialize禁止を確認。新crateは認証/実FS実装/作用を持たず、T4と02/03/親に未結合を残す。

8論理変異はt3/negative.jsonと各rawにactual Cargo rebuild/named FAILED/nonzero/byte・SHA完全復元。duplicate parser、mandatory nullable、管理path、NUL text、saved version、cleanup独立、read text/version、escape envelope。変異中の他edit/build/review無し。

R1点検must2: serde deriveがRaw配列/enum外部tag objectを受理していた。追加regressionの修正前named FAILEDをobject-shape-before.log/enum-shape-before.logへ保存してから、全DTOをdeserialize_map限定Visitor→strict Rawにし、全5wire enumをString限定の手動literal decodeへ変更。書き直した規則全体をR2zeroで再点検。追加2論理保護によりT3は10、現01全体はT1 8＋T2 3＋T3 10＝21有効負対照。最終review件数へtaskcheck must2を混ぜない。

最初のtest生成PythonがRust Unicode escapeでSyntaxErrorとなり、filesを書かずに終わった（test-generation-initial.logは抜粋）。続いた旧values-only0case実行はvalues-only-initial.logへ退避しT3合格数にしない。RawVisitor初回compileのtrait解決13件はshape-current.log/shape-clippy.logへ保持してfully-qualified callへ修正。shape-r2が現在の成功。未使用workspace dependency aliasのmanifest警告はconsumer追加の02までalias宣言を遅らせて除去し、member自体を維持した。どのcompile失敗/0case/warning修正も合格やnegative数へ混ぜない。
