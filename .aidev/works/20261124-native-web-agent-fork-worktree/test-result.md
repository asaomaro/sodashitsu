# 試験結果 · Webのworktree分岐

- [x] AC1。実Gitで候補名、変更、同名と階層の衝突、Gitの登録だけ残ったパス、リポジトリ外とHEADなしを観測。通信で遅らせた前候補は新しい入力を上書きしなかった。
- [x] AC2。通常管理WebSocketと実Gitから指定コミットの新規ブランチ・専用workspaceを作り、元の未コミット変更を保持した。受け取った子の同じrunを明示操作で開き、準備入力と通常入力を観測した。元の端末へ戻って再び入力できた。
- [x] AC3。二度の確定操作で開始は一件。実同一runの会話を別のブラウザで更新すると、前の確認では開始が拒まれ、Git参照とworkspaceは増えなかった。IME合成中のEscape抑止、Tab・Shift+Tab、元端末への入力の隔離を観測した。必須フィルターによる作成結果不明、応答待ちの再表示、切断、資格失効と再ログインの予定パスを観測した。再送はなかった。
- [x] AC4。隔離した固定 `c62e5bca` の生成済みVueをビルドし直し、配布版が同じJS/CSSを配ることを確認した。Chromiumの分岐19件、周辺3件、Vue型検査とVitest659件が通過。固定旧候補 `13d6fb70` は分岐先の選択が見つからず、固定 `b6b12091` では再表示と再ログイン後の予定パスの2件が失敗した。

固定配布とブラウザのログは `/tmp/soda-vue-worktree-verified.8cBAiF/exact.log`。Vueの単体ログは `/tmp/soda-web-worktree-dialog-units.log`、旧配布 `/tmp/soda-vue-worktree-negative.8OhIaK/negative.log`、パス修正前 `/tmp/soda-vue-worktree-exact.jc71L3/regression-negative.log`。実PTYではClaude Codeの実アカウントを使わず、hookと入出力を実行する隔離fixtureを使用した。
