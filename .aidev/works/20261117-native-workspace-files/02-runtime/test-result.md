# テスト結果: actual workspace file runtime

## T1: actual caller / same-publication PJ epoch
Source12（既存7＋新5）、actual AuthService/StateFiles caller3、app回帰52の67 unique passed/0failed/0ignored。raw t1/source.log/caller.log/apps-regression.log。復元後Source12/caller3だけ正常sourceで再buildしpass、server all-targets clippy -D warnings/global fmt成功。再実行/filtered外/compile試行を加算しない。全serverは今255caseだがこのtaskで全255を実行したと主張しない。

PJ変更/解除/往復・削除/同ID document復活でepoch非再利用、同PJの再publication/label/cwd/focus/layout/他PJ変更はtarget不変、同read docとepoch/current guard/一時publication conflictを確認。apps CallerGrantをprivate共通moduleへ移し、型・actual auth/Clients check・same-session意味は維持した。旧module/reexportは残さない。privateactual token issue→loginを使い、bootstrap tokenはsession権限にならないこと、logout/rotate/client stopで既存cloneも拒否、redacted Debugを確認。新caller testはGUI/WS grantの証拠ではない。

5論理guardの一箇所変異（PJ ABA/無関係publication/新documentとmapの同publication/actual session/liveClients）でactual Cargo rebuild/named FAILED/nonzero、finally byte/SHA完全復元をnegative.json/rawへ記録。変異中の他edit/build/review無し。targetの一時getterには未接続のT2消費までcfg_attr(not(test),expect dead_code)があり、T2で削除する。

初回fixtureのpane.labelをStringと誤りcompile E0277になったrawはsource-compile-initial.log/caller-compile-initial.log。Option<String>へ合わせて修正し、compile失敗を機能合格やnegativeへ混ぜない。

## 未検証の穴
T2 actual scope/readonly owner、T3 known ticket一回保存/actual effect/cleanup/lease・shutdown、T4実認証HTTP/body、T5実binary全結線/外部恒久smokeは未実装。served Vue/keyboard/focus/PTY非漏洩は03/親、他OS/正式性能/残Git・remote/operator/desktopと上位全機能は未完了。

## T2: actual readonly scope / bounded IO ownership
Actual AuthService/StateFiles/Clients/Source/ControllerLinkとprivate PJを使う15 unique passed、0 failed/ignored（t2/lease-positive.log）。初回13caseにglobal128document限界とabandoned observerを追加。実HTTP/Hub/GUI grantの証明ではない。scope同owner/epoch/physical identity再利用・TTL非延長、per-session8/global64 scope・per32/global128 document、explicit PJ無し/不明workspaceのIO前拒否、PJ解除/ABA/物理root差替え/別runtime session拒否、logout後late read ticket非公開、SourceBusy一時扱い、queue8/actual worker2を確認した。

停止testはblocking closure入口のbarrierで止め、observerだけTokio仮想時計で5秒期限切れにし、shutdown待ち取消後のretry/repeatとclosed admission/結果非公開を確認。実syscall5秒測定ではない。abandoned observer testはbaselineからのStateFiles参照+1をactual closureが保持し、caller future abortでも失わず、release後shutdownがjoinする。blocking barrierは実file FDを既に開いた証拠ではない。

8論理保護（別runtime auth/scope owner/document TTL/scope per-owner/document global/document per-owner/late auth/closure namespace lease）の一箇所変異でactual rebuild、各named FAILED/nonzeroを記録（t2/negative.jsonと各raw log）。finally exact bytes/SHA復元。コンパイル失敗/時間超過をnegativeへ数えていない。clippy all-targets -D warnings通過（t2/clippy.log）。復元後正常sourceの再build結果はt2/restored.log、fmtはt2/fmt.log。

初回は既存Source::publish_fixtureを見落とし同名追加してE0592（t2/initial.log）。重複を削除。次のt2/compile-fix.logは12/13pass後、Tokio仮想時計とblocking workerの組合せでshutdown timeoutの自動進行を待ち続け、rootが試験を取消（exit130）。仮想時計の明示advanceへ直したt2/clock-fix.logは13pass。取消試行を合格/negativeへ加算していない。test buildのunfulfilled lint expectationはcfg_attr(not(test))へ限定し、未接続production module全体の暫定dead_code expectationはT4のHTTP/Shared結線で除去する。

T2 taskcheck R1 should1を修正。15caseのlogout testを強化し、blocking test barrier内の実Context.ensure_liveがcancelを観測するまで待ち、release前の失効intentと結果Cancelledを検証する。Clients::RevocationSinkにcoalesced watch<()>を追加（session情報/増殖queue無し）、ownerはactual auth再検査後cancel。通知だけ除去したrevocation-intent-negative.logはnamed FAILED/nonzero、revocation-negative.jsonでexact復元。T2の有効negativeは当初8+修正1=9、unique positive caseは増やしていない。初回8のlate-auth negativeは修正前callback保護への証拠、新しい通知と冗長となった現testへ同じ有効性を主張しない。復元後はrevocation-restored.log、shared Clientsの回帰lifecycle-regression.log、clippy/fmtはrevocation-clippy.log/revocation-fmt.log。
