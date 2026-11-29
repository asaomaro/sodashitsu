# 進捗基準 v2 の範囲分割（受入前）

元の `T9.02.structure-management` は、未受入の workspace・tab・pane 編集を一つの重み `1/12` に含めていた。今回のタブ管理だけを受け入れられるよう、同じ行の中で次の範囲へ分ける。

| 旧項目 | 新項目 | 重み | 受入状態 |
| --- | --- | --- | --- |
| structure-management | tab-management | 1/36 | remaining |
| 同上 | workspace-management | 1/36 | remaining |
| 同上 | pane-management | 1/36 | remaining |

三項目の和は `1/12`。元の 67 行と行の重みは変えず、分割した項目以外の定義・受入・証拠も変更しない。受入済みの分割・方向選択・拡大は既存 `T9.02.layout` に置いたままとし、個別ペイン編集に重複加算しない。

受入重みは変更前後とも `500999/9240`、受入率 **80.9263746204%**、完全受入は **45/67**。件数は分割に伴い 128/223 から 128/225 になるが、件数比を進捗率に使わない。このコミットに新たな製品受入はない。

`migration-progress.py --check` は合格。v1 との `--json --previous` は定義変更を正しく `incomparable` と返す。これは同一基準の受入実績比較ではない。v2 の受入前 JSON を保存し、製品検証後のタブ受入だけを同一 v2 と比較する。受入前のコミットは後続の受入記録から参照する。

一次記録は `.git/aidev-notification-fixtures/tui-tab-management-primary/` の `progress-v1.json`、`progress-v2-before-acceptance.json`、`progress-baseline-refinement.json`。範囲・重みの保存は work 全体の cross と最終独立レビューでも確認する。

## 正式受入の更新

タブ管理のみを accepted にした。受入前 v2（`51ff711f`）と同じ重みで、500999/9240 → 1503767/27720 行相当、80.9263746204% → 80.9678339902%、+0.0414593698 ポイント。完全受入は45/67のまま。受入状態と証拠以外の JSON は同一であることを照合し、`--check` と `--json --previous` が合格した。[比較](evidence/progress-acceptance.json)
