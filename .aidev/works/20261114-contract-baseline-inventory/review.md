# レビュー: 契約台帳

## タスク点検ログ
- [must][conv:-] T1: output親directoryを境界検査前に作り得た。既存ancestorを解決して原典外を確認してから生成するよう修正。実CLIをfake referenceへ向けた回帰テストを追加。
- [should][conv:-] T1: installとrestore両方失敗時に旧backupも消していた。復元失敗時はbackupを保持してエラーへ場所を記録。filesystem rename fault注入で確認。
- [should][conv:-] T1: expectedの形/blockedとrow statusの不整合を通していた。出力の厳格なshape検査と状態整合を追加。
- [should][conv:-] T1: Python最適化時にassertが無効になって成功した。optimized実行を明示拒否する。
- 4修正とも修正部分だけ戻したnegative controlが失敗し、byte一致で復元後8testsが成功。rawはnegative-inventory-tools.txt。固定synthetic入力のvocabularyも検査側で独立定義した。
