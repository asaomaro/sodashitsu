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

### cross R1（タスク横断）
- [should] canonical文書64KiBと入力64KiBの結合で、無条件pretty-printが有効な単一Entryを膨張させて編集不能にする。2Entryの最大文書試験ではこの境界を覆えていなかった。根拠 web/src/components/RegistrationEditor.vue:66 / 同askRemove [conv:-]

T3 R1: CHECK ok / FINDINGS 0。重要点検へ追加したcanonical→editable共通整形と両consumer、実単一Entry最大文書/削除控え、負対照・厳密復元・再build正対照、T3文書/limit/style/追加試験を独立確認。
cross R2: CHECK ok / FINDINGS 0。前指摘と修正結合のみ再確認。64KiB canonical→表示→raw入力の両consumer、raw user入力のexact保存を点検。R1 should1は修正済み、round上限は据置き。

## 最終レビュー R1
fresh独立context `/root/editor_final` は CHECK ok / FINDINGS 0。requirements/design/architecture/tasks/decisionsと全leaf差分462b1e5..2da0234、正式testの外部committed/独立target全18・57browser/120frontend（extensions23/topology4を含む204suite case）、raw/focus/sizeの負対照と失敗履歴を点検した。rootも要件/価値/規約と13AC coverage gap0を照合。単一canonical Entryのpretty膨張はcross R1で修正し、T3/cross R2が通過。未解決must/shouldなし。
複数責務を跨ぐためwalkthroughを作成。既存管理を緩めず、新規current専用で、元repo/稼働server/実stateを不変更。native親T7の残package/SDK/services、他OS/正式性能を未完了として引き継ぐ。
