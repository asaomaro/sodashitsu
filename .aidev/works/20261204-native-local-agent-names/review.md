# レビュー

## タスク点検ログ

- T1 R1 Terra medium: must 1。名前設定の前面確認が publish_run 外にあり、確認と適用の間の交代を拒否できない。同期的な既存 proof.current() を期限判定とともに publish_run 内へ移し、Source・通常grant・runを保持した適用点で確認する。画像の採取は既存workerのまま。修正差分の再点検と限定実行待ち。
- T1 R2 Terra medium: findings 0。適用時の前面再確認への修正だけを再点検。独立点検の実行記録は metrics.yml、テストの実行主体はroot。
