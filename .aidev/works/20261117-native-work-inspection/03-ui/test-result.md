# テスト結果: current work inspection Vue（進行中）

## T1
- strict DTO/readonly owner/native Client HTTPの53 unique pass（t1-initial.log）、中央Clientへ手を入れたため既存Vue全体411 unique pass（t1-web-related.log、同じ53は重複加算しない）。型検査pass。unitのtransport/socket/catalogueは明示fixtureで、actual auth/API/served DOMの受入証明とはしない。actual serviceは02-runtime済み、UI結合はT2/T3/親へ残す。
- t1-negative.log:14 variants/13 logical policies（expiry timerと最終採用は1expiry policy）、actual Vitest transform/実行/named assertion failures、全source exact bytes/SHA復元。catalogue/workspace識別、source provenance、Unicode scalar metadata、unique IDs、partial診断、actual text SHA、one actual request、current intent/PJ ABA、manual project refresh、expiry lifecycle、HTTP response correlation、readonly failure分類、connection epoch最終照合。tool timeout/transform errorを負対照へ加算しない。
- 解決前に待つ実promiseはgateしてlatest一件だけを保持。close/disposeでも実settlementまで所有し、kind/refresh/本文/資料/戻る、全publicationのABA/無関係更新、通常接続復帰/期限での非再送、本文hash/版/ID相関、finite UTF8 streamed response/errorとreader cancel、content type/status/declared byte limit/duplicate JSONの拒否を検証。NUL/未対surrogate/不正shapeは救済しない。
- coding unplanned_lookups=1（unitの配置アンカー訂正、decisions D1）。T2 dialog/App、T3 served browser/恒久smoke、cross/fresh final/親結合/他OS/正式性能は未実施。

- mutation全復元後53 uniqueもpass（t1-positive.log）、型検査pass（t1-typecheck.log）。全Vue411にはこの53を含む。UI/browser自体はまだ実装・受入前。

## T2（実装・検証中）
- production Vue buildと完了したRust release再build後のactual browser初回は1 pass/2 fail（t2-browser-initial.log）。textarea.value/実clipboardはブラウザの通常のCRLF→LF表現となり、原文CRLFとのbyte一致を求めるtest仮定が誤りだった。productに変換/互換コードを追加せず、実ブラウザが受け取ったHTTP本文/hashはCRLF原文と照合し、DOM/clipboardの表示期待をLFに訂正。unitではraw本文/hashを改変しないことを検証済み。rawログと失敗画面の直接観測で確認した。

- t2-browser-refined.logは2 pass/1 fail。Playwright selectOptionは元の検索inputからfocusを移さず、候補応答もfocusを奪っていなかった。種別selectが最初からfocusされるというtest仮定を修正し、Tabでselectへ移動してから選択し、応答後もそこに残ることを検査する。製品へ結果到着時のfocus移動は追加しない。

- T2のactual served基本3ケースpass（t2-browser-positive.log）。実private初回processからactualsession/PJ設定/metadata/rule/skill/resource/back/kind、script非評価、plain readonly本文、raw HTTP CRLFと実SHA、DOMと実clipboard、native keyboard/IME/Escape/close focus、modal中の実PTY browser frames非増加、PJ未設定の案内だけ/無HTTPを確認。新harnessは初回からprivate HOME/config/engine/PATH/cwd/state/PJ/ports、system admin実在時は走査前fail。
- t2-negative.log:2 logical policies/2 variants。readonly指定とheading focusabilityをそれぞれ一箇所外し、実production Vue build→完了したRust release再build→actual browserのnamed DOM assertion failureを確認。sourceと全web/distをexact bytes/SHA復元。raw個別browserログもt2-negative-*-browser.logに保持。tool/server起動timeoutやcompile failureは負対照へ加算していない。復元後normal Vue build/完了したRust release再build/actual browser基本3件もpass（t2-build-restored.log/t2-server-build-restored.log/t2-browser-restored.log）。
