# 点検記録

## 上流点検
requirements R1: CHECK ok / FINDINGS 0。独立contextで内部一貫性を確認。

design R1: should2。自動pollの累計上限欠落と、再open時の草稿/source versionの未確定を記録してから修正。累計30回・手動1回、明示close破棄/再接続時は草稿を再bindせず保存不可とした。
design R2: CHECK ok / FINDINGS 0。前指摘と修正箇所のみ再点検。
architecture R1: CHECK ok / FINDINGS 0。構造と寿命を独立点検（初回の返却formatだけ訂正、再点検roundではない）。
tasks R1: CHECK ok / FINDINGS 0。3task/13AC/依存と重要点検の範囲を独立確認。

## タスク点検ログ
T1 R1: CHECK ok / FINDINGS 0。newnamespaceのstrict read/record、raw Entry/immutable id/target/version、current WS header/epoch/read取消/no replay、旧Control非変更を独立確認。実Vue build/typecheckとfrontend119件成功。raw正規化だけへ戻した負対照は指定assert失敗、source bytes/SHA厳密復元、再build/全119正対照成功。

T2 R1: CHECK ok / FINDINGS 0。新editorのraw確認/target/source失効・送信とreadの寿命・累計30/手動1回・session/late reply・native dialog/focus/keyboard・App全blockingと実13scenarioを独立点検。rootが見つけたfocus2種を修正し、それぞれ保護1点のactual web/native build負対照失敗、source bytes/SHA厳密復元/再build/関連5browser成功。全frontend119成功。初回restart fixtureの誤りとfocus失敗はtest-resultの生証跡へ保持。最新code全13/既存40の単一runは正式testへ残す。
