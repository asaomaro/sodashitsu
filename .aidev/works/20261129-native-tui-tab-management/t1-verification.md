# T1 検証と独立点検

private Linux listener の表示証明付きタブ追加・改名・終了を既存 actor/domain/topology に接続した。public listener からは到達できない。新経路は 128 KiB の本文上限と現行の 16 KiB label を扱い、既存 Focus/Zoom/Split の形式と条件を維持する。

主担当が一次コードを読み、既存 release target でビルドした保存済みのテストバイナリを実行した。protocol `local_tui` 4 件、server の private bridge 8 件と適用後エラー分類 1 件が合格。繰り返しの実行を新しいケース数に加算していない。独立 T1 taskcheck R1 は指摘 0 件。

private bridge の新規試験は、public 404、本文 128 KiB ちょうどと超過、最大エスケープ label、古い digest/run、終了の pane 集合、追加・終了と focus、停止時の空 proof、保存中の grant 失効後の結果不明と保存、受付前の認証拒否を含む。

負対照は次の四つ。いずれも実際に修正箇所を無効化して release ビルドしたテストが目的の assertion で失敗し、元ファイルを `cmp`・SHA-256・mode で復元確認した後、同じ保存済み正例の該当試験が再合格した。

| 無効化した条件 | 検出した試験・失敗 |
| --- | --- |
| JSON の空 struct variant を unit variant に戻す | management wire の余分な項目を拒否する assertion |
| nullable focus の必須 deserializer を外す | management wire の focus 欠落を拒否する assertion |
| 適用後 ShutdownIncomplete の fault 化を外す | 状態 Running と期待 Fault の不一致 |
| 可視 run 群の一致検査を外す | 古い run の HTTP 409 を期待する assertion |

生出力、argv、exit、mutation patch、復元結果、保存バイナリの hash は `.git/aidev-notification-fixtures/tui-tab-management-primary/` の `protocol-positive-v3.*`、`server-positive-v3-*`、`positive-v3-*.json`、`negative-protocol-{unit,nullable}/`、`negative-server-{fault,displayed-run}/` にある。work 全体の test-result に失敗出力を引き継ぐ。

実 Close Busy に伴う物理的な停止の結合試験は行っていない。適用後 Busy の結果分類は単体で確認し、停止指示が Busy 判定より先にあることは既存 `topology::apply_change_inner` の一次読解で確認した。副作用なしを publication 不在から推定しない。TUI の実操作、work 全体の受入、cross と独立最終レビューは引き続き未完了。
