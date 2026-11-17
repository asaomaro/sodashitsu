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

## T3（検証中）
- actual追加browser9ケースpass（t3-browser-initial.log）：partial/changedとmanual refresh、実応答遅延のkind/close/別dialog focus、無関係Source publicationでmetadata/body/query/clipboard/PTY維持、実PJ ABA/解除、actual logout→login、実native WS接続の更新、browser clockで期限切れ（接続ready維持/非再送）、全keyboard resource/back/close。fake GUI/WS grantを作らず、PJ変更の前提はbrowser受信のactual welcome IDから実APIを使い、次のUI操作はDOM反映を待つ。
- 追加focus/layout初回は1 pass/1 test timeout（t3-browser-focus-layout.log）。狭い390pxで1024文字metadata/bodyの幅はpass。hidden openerのfallback focus自体はpassし、末尾のgetByRoleが自分で非表示にした元ボタンを探索し続けたtest誤り。元elementの同定はCSS locatorで保持するよう訂正する。timeoutは負対照へ加算しない。

- T3負対照初回のSource通知除去はactual web/Rust rebuild後のnamed DOM failure。phase通知除去は更新buttonが無効のままで、click actionがtest timeoutとなった（t3-negative-initial.log/t3-negative-phase-action-timeout.log）。このtimeoutは有効負対照へ数えない。操作前に「接続readyなら更新が有効」をDOMから明示assertするようtestを補強し、normal状態のpassから確認し直す。本体source/assetsは全exact復元済み。

- T3改良後の3 policy/3 variantsは全てactual Vue build→完了Rust release再build→named DOM assertion failure、全source/assets exact bytes/SHA復元（t3-negative.logと各個別browser.log）。Source state consumerのcallback一箇所からwork.observe/syncWorkを外すとstale表示が失われ、phase consumerのsyncWorkを外すとready復帰後の更新が無効、focus fallbackを外すとhidden opener後の現在操作へ戻れない。最初のphase click timeoutをこれらへ重複計上しない。
- 全復元後のnormal Vue build/typecheck・完了Rust release buildとactual全14browser pass（t3-*-restored.log）。既存files-ui15/端末関連4もpass（t3-related-files.log/t3-related-terminal.log）。関連browserのworkerもprivate HOME/TMPDIR/PATH、既知toolcacheだけ明示した環境で実行。中央Appへの変更後の全Vue411 unit pass（t3-web-related.log）。計444 unique（411unit+14新browser+19関連browser）、同じケースの初回/復元/再試験を重複加算しない。frontend負対照合計18 policies/19 variants、全復元済み。
- docs/work-inspection.md/README導線と恒久--work-inspectionにVue unit/build→Rust embed再build→actual browserを追加。全task/cross、committed外部target恒久smoke/fresh finalと親横断の受入は次に実施する。他OS/正式性能・上位残機能は未完了。
