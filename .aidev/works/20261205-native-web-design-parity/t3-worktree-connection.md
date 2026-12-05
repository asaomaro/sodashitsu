# T3 worktree 導線の接続調査

調査対象は固定参照 `/workspaces/sodashitsu-main-live-assistant-agents` と Rust 現行ソース。実装・実行検証はしていない。ここでの「worktree 削除」は Git の checkout 自体の削除、「関連 workspace を閉じる」は checkout を残して pane/workspace を閉じる別操作。

## 元 Vue の操作と契約

- `ContextMenu.vue` の workspace と worktree グループに「新しい worktree」「worktree を開く…」があり、`client-core/src/keys/bindings.ts` の `newWorktree`、`openWorktree`、`removeWorktree` からも操作する。`ActionDispatcher.ts:460` 以降は作成と一覧のどちらでも先に `worktree.list {workspaceId}` を呼ぶ。
- `WorktreeListResult` は `worktreeRoot`, `repoName`, `suggestedBranch`, `entries: [{path, branch: string|null}]`。`WorktreeService.ts:141` は最初の pane の現在位置から repo を特定し、Git の `worktree list --porcelain` を読む。bare と prunable は落とし、空一覧はダイアログを開かず通知する。作成ダイアログは branch 候補を入力・全選択し、入力に合わせた作成パスを表示する。既定の作成根は `~/.sodashitsu/worktrees`。
- `worktree.create {workspaceId, branch}` は checkout を作り `{path}` を返すだけ。ブランチが既存ならそのブランチを checkout、なければ HEAD から新規作成する。クライアントは返った path を `workspace.create {cwd, label}` に渡して開く。既存 workspace の cwd と選択 path が一致する場合は新規作成せず移動する。detach はパス末尾を名前にする。Git に記録された path の返却は重複表示防止に必要。
- 一覧の行・Delete/Backspace、または現在の linked worktree のキー操作から削除確認へ進む。`worktree.remove {workspaceId, path, force}` の workspaceId は操作元、path が対象。通常失敗の dirty または locked は再確認し、force では Git に `--force --force` を渡す。Git 削除が成功した後だけ、cwd が path と完全一致する最初の workspace を閉じる。失敗時は workspace を閉じない。結果後の一覧再表示は新しいダイアログを奪わず、操作元自体が閉じられた場合も再表示しない（`WorktreeService.ts:204`, `ActionDispatcher.ts:520`）。
- `ConfirmDialog.vue` の「束ねた worktree も一緒に閉じる」は、対象が repo 項目の先頭で複数メンバーがある時だけ表示し、初期はオフ。`SessionModel.ts:593` の `repoMembers` は checkout ごとに代表を選び、他の手動グループも含める。`SessionService.ts:736` は閉じる前に対象を確定し、選択された workspace 群を順に閉じ、最後の workspace が無くなったら再作成する。これは Git の worktree を削除しない。

## Rust 現状

- 採用 Vue のコンポーネント・dispatcher は残るが、`web/candidate/native-connection.ts` に `worktree.list/create/remove` の対応はない。`native-management.ts:109` と採用 dispatcher は一括閉鎖を拒否する。`workspace.create` は explicit `cwd` と `label` をすでに受け、既存 launch と rename へつなぐ。既存 worktree を開く後半は再利用できる。
- `/api/v1/workspace-organization/items` は実 Git の repo/worktree keys と代表を返すが、開いていない checkout のパス・ブランチ・一覧、作成、削除は提供しない。グラフ用 cache や items を checkout 一覧と見なしてはならない。
- `runtime/git_history/fork_preview.rs` と `checkout.rs`、`broker.rs::fork_preview/fork_checkout` は既存の bounded Git worker、対象の再検証、checkout の場所・同一性、branch の検査、repository lease、子プロセスと不明結果の扱いを持つ。`fork_preview` の list 読取は対象 path の登録確認に限られ、一覧 DTO ではない。fork 用 checkout は新規 branch の `--no-checkout -b` と materialize で、既存 branch は `BranchExists` で拒否する。fork RPC は agent/pane 専用なので汎用 worktree API としてそのまま呼べない。
- Rust の通常 workspace close は `runtime/panes/workspace_management.rs` の inspect/digest → 1 workspace の `Edit::CloseWorkspace`、既存 `apply_change_report` と grant を使う。複数対象の一括操作、Git 削除後の workspace close、汎用 Git worktree remove は見つからない。単にクライアントで古い配列をループして閉じると、確認後に対象が変わった場合と途中結果不明を表せない。

## 最小の接続案

1. 現行の browser 通常 cookie・live connection grant・actor なしを入口に、source workspace UUID を対象とする typed な一覧／作成／削除を加える。現在位置と repo はサーバ側で確認し、既存 `Worktrees`・`git_history` の対象固定、有界 pool、Git 子プロセス、repo 検査・lease・結果不明の所有を共用する。画面は既存の採用ダイアログと dispatcher の `worktree.*` を adapter から新 API に結ぶ。旧 RPC 互換サーバや独自管理画面は不要。
2. 一覧は Git の実際の worktree 一覧から path と branch を返し、bare/prunable を除く。作成根・repo 名・候補は既存 fork preview の計算を抽出して共用し、ダイアログ表示と実際の path を一致させる。作成は fork checkout の既存検証・所有処理を再利用しつつ **既存 branch の checkout** を明示的に実装する必要がある。現在の fork 固有の「既存 branch 拒否」をそのまま転用しない。実際に Git が記録した path を確認して返し、その後の workspace 開設は既存 `workspace.create` を使う。新規 checkout 成功後に開設が失敗・応答喪失した場合は checkout が残る事実を伝え、自動再送・再作成しない。
3. 削除は一覧で観測した対象の Git 登録・repo と path の同一性を確定直前に確認し、既存の bounded process/lease を利用する新処理が必要。通常失敗 dirty/locked は採用 UI の再確認に対応し、force は明示確認後のみ二重 `--force`。Git 削除の確定後にだけ、現在の状態で同じ cwd の対象 workspace を検証し既存 close 経路へ渡す。Git が成功して workspace close の保存・終了が失敗／不明な場合は部分結果として区別する。取消や接続切断で受理済み削除・終了を放棄しない。
4. 関連 workspace の一括閉鎖は既存 items の代表とメンバーを使って **確認用対象を固定**し、確定時に strict Git 観測・所属・各 workspace/pane/run を再照合したうえ既存 close と保存・終了の経路へ渡す。対象は元 Vue の `repoMembers` と同じ代表のみで、項目先頭以外では単独 close。手動グループ所属は対象選別に使わない。途中で不明・一部成功ならその状態を返し自動再送しない。最後の workspace の扱いは Rust の現行 close 契約を確認して維持する。

## 検証の焦点

実 Git fixture で通常／detached／bare・prunable 一覧、既存 branch と新規 branch の作成・開く、既に開いている path の再利用、dirty／locked の通常拒否と確認後 force、削除失敗時 workspace 不変、削除後 close・途中結果不明を確認する。関連閉鎖は代表と非代表・別手動グループ・duplicate checkout・確認後の Git／pane／接続変更・最後の workspace を確認する。browser は元のメニュー・キー・ダイアログ、取消と force 確認、送信数と成功後の画面を対象にし、既存 actor/bridge 拒否・grant 失効の確認を含める。
