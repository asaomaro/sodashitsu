# タスク · Git worktree 外枠の一括移動

- [x] T1。既存の配置要求で外枠を特定し、その全所属・現在座標を再確認して、一回の補正と保存に通す。通常の移動と比較し、部分・古い構成・未配置を試験する。独立点検対象。
      AC: AC2, AC3
      対象: crates/domain/src/graph_links、crates/server/src/runtime/ws
- [x] T2。外枠の見出しのドラッグを既存の移動・描画・取消に結線し、丸めと判定を共有する。全員の起点が一致する場合にだけ、競合を安全に再試行する。独立点検対象。
      AC: AC1, AC2, AC3
      依存: T1
      対象: web/src、web/tests
- [x] T3。実Git・二つのChromium・通常PTYで、仮移動、保存、確定前後、取消、位置の相対性を観測する。固定配布版で比較し、起動確認と差分全体の独立レビューを記録する。
      AC: AC1, AC2, AC3, AC4
      依存: T2
      対象: web/e2e、docs
