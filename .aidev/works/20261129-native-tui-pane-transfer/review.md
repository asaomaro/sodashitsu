# レビュー：通常TUIで既存のペインを別のタブへ移す

## タスク点検ログ

- T1 R1 — 別コンテキストのTerra mediumでdomain/protocol/serverの実装と試験差分を静的に点検。`CHECK: ok` / `FINDINGS: 0`。基準HEADは8ccf032d、固定入力はt1-ready-v10（全1224入力）。正確性・規約適合が対象で、実行テスト・負対照・T1の完了判定はrootが引き続き実施する。TUIと結合受入は未実装の後続タスクであり、この点検の合格に含めない。

- T1 R2 — v10の実行で検出したテスト前提の修正2ファイルだけを別コンテキストで再点検。`CHECK: ok` / `FINDINGS: 0`。v10 baselineのSHA完全一致を確認して作った[差分](evidence/t1-r2-fix.patch)を使用。[一致の記録](evidence/t1-r2-baseline-proof.json)。保存結果後・fault前の停止位置と、未置換／置換済みの観測の整合を確認した。v11の実行と負対照はrootが引き続き実施する。

## 全体レビュー

未実施。cross、正式起動、最後の独立レビューは全タスク完了後に行う。

## T2 タスク点検 R1

- [must][conv:-] crates/tui/src/view/tab/pane_transfer.rs:418 サイズ／描画条件の検査が先に全キーを捨て、小画面でEsc・Ctrl+C・確認中nの取消ができない。 / 対応: 修正へ
- [must][conv:-] crates/tui/src/view/tab/pane_transfer.rs:52 長い名前を識別子より先に描画し、空親表示も切り詰められる。details_fit未接続のため読めなくてもApplyできる。 / 対応: 修正へ

## T2 タスク点検 R2

R1の取消と実際の識別子表示／確定抑止の修正を再点検。残指摘1件。

- [should][conv:-] crates/tui/src/view/tab/pane_transfer.rs:130 識別子が長くdetails_fitに収まらないとき、5行一覧と確認で拡大案内が出ず確定キーだけが効かない。 / 対応: 修正へ。修正差分はcrossと独立最終レビューで確認する。

### T2点検後の修正と検証

R1の2件とR2の1件は修正済み。固定v6でTUI全266件、単独確認キーと最終描画の実負対照2件、復元後の同じ固定正例を確認した。R1修正の[再点検差分](evidence/t2-r2-fix.patch)、上限後の[拡大案内の最終差分](evidence/t2-post-r2-fix.patch)。後者の独立点検はD16どおりcross／独立最終レビューへ渡す。

## タスク横断点検 cross R1

別コンテキストのTerra mediumで、196e5a6e..b1607f0eのタスク横断不変条件を独立点検した。`CHECK: ok`／`FINDINGS: 0`。保存・同期切替・Source公開、通知と権限、producer/consumerの型とgrant、共有pending／候補描画・ACK・最終証明の整合を対象とした。D15のT1最終fixture差分とD16のT2拡大案内の最終差分も点検へ渡した。全体要件の独立最終レビューは正式smoke後に実施する。

## ラウンド1（独立最終レビュー）

実装・タスク点検を担当していない新しいコンテキストのTerra mediumで、196e5a6e..b1607f0eの全変更と最新の正式smoke／工程記録をレビューした。要件・価値・正確性・規約・保守性が対象。`CHECK: ok`／`FINDINGS: 0`（must0／should0／nit0）。外部／固定TypeScriptの一次照合はrootがresearchで実施済みであり、この独立レビューへ委譲していない。D15／D16の最終差分とテストの整合も含め、未解決指摘なし。coverageは全14 AC、struct0／cover0で基準から変化なし。
