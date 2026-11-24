# 調査 · Git worktreeのローカルグラフ構成

## 固定TypeScriptの判定

参照は176b20258b2082fa92b70abebc07e08e3023caef。packages/server/src/session/SessionService.ts:569 は明示プロジェクト、最初のタブの分割順の先頭ペインの現在の場所、開いた場所の順を使う。同600は完了した判定の場所と、採用時点の場所が等しいか確認する。packages/server/src/git/GitInfoPoller.ts:162 はHEADを読めない結果を管理外とし、一度HEADが読めた後でメタデータやプロセスの確認に失敗すれば不明とする。メタデータの絶対位置はGitの --git-common-dir と --git-dir を見て、本体の鍵と各worktreeの鍵を分ける。

packages/server/src/session/SessionModel.ts:1268 は、同じ鍵を最初に持ったworkspaceを代表として保ち、閉じた場合は次へ渡す。同時に決まる場合の比較基準は作成順。packages/client-core/src/workspace/workspaceGrouping.ts:99 は本体の代表を先頭、続くlinked worktreeを開いた順とする。本体が開いていなければ現存する最初の代表が先頭。同120は代表が二つ以上あるときにだけ別の外枠を作る。packages/client-core/src/graph/structure.ts:83 は代表でないworkspaceを通常の個別枠として維持する。見出しの外枠と既存のユーザーグループは別の階層。

## Rustの配置と入力

crates/domain/src/graph_layout/arrangement.rs:6 は文書のworkspace、タブと分割順から個々の枠を返す。crates/domain/src/graph_layout.rs:177はTop::Worktreeに子枠と外枠を既に持つ。crates/domain/src/graph_links/arrangement.rsの配布ビューはworkspaceの枠だけを返す。既存Vueの厳密な応答検証を維持し、リポジトリー全体の外枠の配布と表示は後続でつなぐ。枠、配置候補と重なりの判定は同じ内部構成を使う。

crates/terminal/src/metadata.rs:35はOSC 7を有界のfile URIとして検証し、同129のlocal_pathは現在OSのローカルパスだけを返す。LiveSession::metadataで現行ペインから得られる。停止とアプリのときは開いた場所に落とす。crates/server/src/runtime/panes/hub.rsのgraph_ioはHubの待ちを越えて通常入力の処理を続ける。Git確認は同じ保存・移動の待ち行列に長時間乗せない。

crates/extension-host/src/store/root.rs は.gitディレクトリー、gitdirポインターとcore.bareを安全に囲い込んでいる。拡張承認のための住み分けと既存のルート契約は保つ。そこではHEADのファイルの存在を確認するが、コミットの無いリポジトリーか、commondirが実際の作業ツリーの共通領域かまでは判定しない。crates/server/src/runtime/git_history/repository.rsの固定済み履歴リポジトリーの形は変更しない。

## 実Git照合

隔離ディレクトリーに本体、二つのlinked worktree、内部の子ディレクトリー、別名のリンク、別の.git領域、未コミット、管理外を用意した。実行順はHEAD、同じ現在場所から共通領域とworktree領域。linked二つは共通領域が同じで各worktree領域は異なった。本体の子と別名は同じ二値。separate-git-dirは.gitがファイルでも共通領域と自身が同じ。未コミットと管理外はいずれもHEAD終了128だった。この照合を配布版の試験に使う。

crates/pty/src/linux/observation.rs:54は所有するPTYの前面グループを取得し、開始プロセスと同じ端末および親子関係を検証する。crates/pty/src/linux/observation/proc.rs:183は各プロセスのprocディレクトリーを開いたまま保持し、前面やPID再利用による交代を検査する。現在の場所はこの同じ範囲に絞って読む。OSC 7が送られない通常のシェルも対象にできる。
