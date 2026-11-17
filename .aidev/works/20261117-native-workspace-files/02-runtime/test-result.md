# テスト結果: actual workspace file runtime

## T1: actual caller / same-publication PJ epoch
Source12（既存7＋新5）、actual AuthService/StateFiles caller3、app回帰52の67 unique passed/0failed/0ignored。raw t1/source.log/caller.log/apps-regression.log。復元後Source12/caller3だけ正常sourceで再buildしpass、server all-targets clippy -D warnings/global fmt成功。再実行/filtered外/compile試行を加算しない。全serverは今255caseだがこのtaskで全255を実行したと主張しない。

PJ変更/解除/往復・削除/同ID document復活でepoch非再利用、同PJの再publication/label/cwd/focus/layout/他PJ変更はtarget不変、同read docとepoch/current guard/一時publication conflictを確認。apps CallerGrantをprivate共通moduleへ移し、型・actual auth/Clients check・same-session意味は維持した。旧module/reexportは残さない。privateactual token issue→loginを使い、bootstrap tokenはsession権限にならないこと、logout/rotate/client stopで既存cloneも拒否、redacted Debugを確認。新caller testはGUI/WS grantの証拠ではない。

5論理guardの一箇所変異（PJ ABA/無関係publication/新documentとmapの同publication/actual session/liveClients）でactual Cargo rebuild/named FAILED/nonzero、finally byte/SHA完全復元をnegative.json/rawへ記録。変異中の他edit/build/review無し。targetの一時getterには未接続のT2消費までcfg_attr(not(test),expect dead_code)があり、T2で削除する。

初回fixtureのpane.labelをStringと誤りcompile E0277になったrawはsource-compile-initial.log/caller-compile-initial.log。Option<String>へ合わせて修正し、compile失敗を機能合格やnegativeへ混ぜない。

## 未検証の穴
T2 actual scope/readonly owner、T3 known ticket一回保存/actual effect/cleanup/lease・shutdown、T4実認証HTTP/body、T5実binary全結線/外部恒久smokeは未実装。served Vue/keyboard/focus/PTY非漏洩は03/親、他OS/正式性能/残Git・remote/operator/desktopと上位全機能は未完了。
