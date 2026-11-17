# 実装中の検証記録

## T1: caller / Source / admission / actual IO

- private HOME/TMPDIR/PATH、専用 StateFiles/auth/controller/PTY を使用。実稼働 state / CLI / credential 不使用。
- exact source 復元後の通常ビルドで server lib `runtime::agents::tests::` 21 件、既存 `runtime::caller::tests::` 3 件が成功。`cargo fmt -- --check` 成功。生出力は [t1-positive.log](t1-positive.log) / [t1-caller-regression.log](t1-caller-regression.log)。
- 16 論理 guard / 17 変異を個別に実ビルドし、指定 test の FAILED / exit 101 を確認。期限切れと明示取消の settlement は同じ論理 guard の 2 分岐として数える。コンパイル失敗・tool timeout・test timeout を陰性と数えていない。各回 finally で元の全バイトと SHA256 の一致を確認した。
- 対象: runtime pointer / target auth / Context pointer / PJ epoch / literal pane content / terminal kind / membership / Source publication / capacity / frequency / stopping / actual worker ticket / deadline+cancel settlement / owner panic / before IO / after IO。各生ログと復元SHAは `negative/*.log`。
- 初期 fixture は実 ControllerLink のない Source を使って 3 件失敗した。専用 Controller を生成し bind_scope / stop_now する fixture へ修正した。製品不具合や guard 陰性には計上しない。
- T1 は Source 対象と資源の所有まで。actual run / Hub / owner / HTTP / DOM の受入はまだ行っていない。未結線 module の一時的 unused/dead_code 警告は T2/T3 で実利用へ接続する。
