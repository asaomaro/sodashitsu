# テスト結果: current PJ file Core

## T1: project directory policy / same-descriptor names / nlink
`cargo test --locked -p sodashitsu-persist --features test-support` は62 unique passed/0failed/0ignored（既存56＋新6、unit26/integration34/doc2、t1/primary.log）。復元後はnew6だけを実rebuildしてpass（restored.log）、all-targets clippy -D warningsとglobal fmt成功。再実行や各guard変異を62へ重複加算しない。

private default/currentUID/forbidden022、project opt-inによる0770 directoryの非chmod、child policy継承とcurrent mode再検査、owner/invalidpolicy、literal非UTF8名保持・件数/bytes/softcutoff・独立listing位置、NOFOLLOW link/FIFO metadata・hardlink2、root置換後のstale parent拒否をactual FS/Contextで確認。名前から内容を読む権限を作らず、Context-borrowed handle/rawFD非公開/new unsafe無し。

8論理保護の負対照をt1/negative.jsonと各rawへ保存: private mode default、child policy継承、明示owner、metadata NOFOLLOW、listing count、softcutoff、links値、current parent identity。各一箇所変更ごとactual Cargo rebuild→対象named FAILED/nonzero→finally source byte/SHA完全復元。変異中の他edit/build/review無し。最後に正常sourceから再buildし6caseを再確認。compile失敗は有効負対照に数えない。

初回にDirectoryPolicy.checkのprivate範囲と未作成tests moduleでcompile/fmt失敗（initial.logはtoolからの抜粋で完全rawではない）。その後Metadata.links追加でlock.rs内の既存test fixtureの欠落がcompilerにより判明し、singlelink値1を明示した（compile-metadata.logにraw）。どちらも機能合格/有効negativeへ加算しない。private parentや既存atomicモードの契約を緩めていない。

## 未検証の穴
T2元mode atomic prepare/T3 DTO/T4 actual Core FSは未実装。actual auth/Source PJepoch/owned scheduler/HTTP/served Vueは02/03/親へ残す。このT1だけで親ACを受入しない。Git/remote/operator/desktop/上位全機能、他OS/正式性能は未完了。
