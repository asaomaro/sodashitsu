# T3 worktree 削除のファイル権限

`git worktree remove` を既存の Linux Git worker の中で実行できる。checkout と Git 管理ディレクトリの各親に `REMOVE_DIR` が必要になる。以下の権限で置換先のファイル内容と非空の外部ディレクトリを守れる範囲を明示し、既存のプロセス・結果所有を使う。

## 実行と権限

- 現行 `worktree_management::Request::Remove { workspace_id, path, force, expected_revision }` と通常ブラウザ Cookie・接続 grant を使う。`Broker` の有界 Git worker と common ディレクトリの `RepositoryLease` を再利用する。fresh inventory の revision と一致する、正規絶対パスの linked checkout を一意に選ぶ。`ParentDir` で literal な親・対象を開き、対象の `.git` が同じ `<common>/worktrees/<id>` を指すことと、その登録から対象へ戻ることを照合する。main・他リポジトリ・欠落や symlink の対象、および対象と common が互いを包含する配置を拒む。処理開始直前に選択、親と対象の identity、接続 grant を再照合する。
- 現行 inventory revision の入力には checkout 自体の identity が含まれない。確認中に同名・同ブランチへ作り直された checkout を検出するため、既存 revision の内部証拠に一覧の checkout の device/inode を含める。一覧の上限と期限の中で metadata を取得し、取得できない checkout は欠落扱いの証拠にする。削除には選択した checkout の identity が必要。
- 既存 `tool_rules` と `DirectorySpawn` を使う専用の小さな削除設定を加える。Git の作業基準を pinned common とし、候補は固定 Git の `--git-dir=.` と `worktree remove [--force --force] -- <exact-absolute-path>`。外から `GIT_COMMON_DIR` を引き継がない。通常削除は Git 内部が `git status` を起動するため `Fence::for_checkout` 相当が必要。`GIT_OPTIONAL_LOCKS=0`、fsmonitor・hooks・外部取得の抑止、固定 Git/exec path、既存の子グループと期限・出力上限を使う。強制は明示確認を経た `force` がある場合だけ。

| pinned directory | Landlock の最小候補 |
|---|---|
| Git common | `READ_FILE|READ_DIR`。任意の repo metadata 更新権限は与えない。 |
| 対象 checkout と選択した `<common>/worktrees/<id>` | `READ_FILE|READ_DIR|REMOVE_FILE|REMOVE_DIR`。通常 `status` の任意ロックを抑止して、ファイルの書込み・新規作成・rename 権限なしで実 Git を確認する。 |
| checkout の直属親と `<common>/worktrees` | 追加権限は `REMOVE_DIR` のみ。checkout の操作元全体の再帰 READ は付けない。Git が最後に空の `<common>/worktrees` を掃除できなくても終了結果に影響しないため、common 親への削除権限は不要。 |

## 保証の範囲と結果

- Linux Landlock `hook_path_rmdir` は削除する inode ではなく親に `REMOVE_DIR` を要求する。`PATH_BENEATH` の権限は配下に及ぶので、親への追加権限は空の子孫ディレクトリの削除も許す。選択した checkout の READ とファイル削除権限は開いた inode 側に付く。通常の差替えで別 inode が入っても、その権限を得ない。外部の symlink 解決先にも別の許可がなければ権限は及ばない。既に許可された階層内へ同じ UID が内容を移動するケースや、元の inode に対する外部からの変更は Landlock の別の問題になる。 [Linux kernel `fs.c`](https://github.com/torvalds/linux/blob/v6.12/security/landlock/fs.c#L1338) [Landlock の権限](https://docs.kernel.org/userspace-api/landlock.html#filesystem-flags)
- Git の再帰削除は `opendir` が EACCES の場合も `rmdir` を試す。このため、最後の照合後に同じ名前へ差し替えられた空ディレクトリは消え得る。管理ディレクトリ側では common の READ も適用されるため、差替え先の中の空ディレクトリも削除し得る。差替え先への `REMOVE_FILE` と書込みは拒まれる。引数の一意な選択と pinned FD で観測可能な名前の競合を拒み、同一 UID による最終 `rmdir` 時点の全差替えは残る。原典 `DefaultWorktreeService.remove` も同じ Git コマンドを使い、`ChildProcessGitRunner` はサービスと同じ OS 権限で起動する。 [Git `dir.c`](https://github.com/git/git/blob/v2.54.0/dir.c) [Git `worktree` の対象検証](https://github.com/git/git/blob/v2.54.0/worktree.c)
- Git は checkout の再帰削除で失敗しても登録削除を試す。exit 0 と checkout 名・選択登録の消失を確認してから、元 Vue と同じく開いた場所が一致する workspace のみ既存 close/save 経路に渡す。`Dirty`・`Locked` は前段の既知拒否として扱う。他の非0、時間切れ、名前戻り・不一致は削除結果不明に寄せ、削除確定後の close 失敗は `RemovedCloseUnknown` とする。限定 stderr は固定エラー分類に使う。受理済み child の収集・終了と、確定済み削除に伴う close を HTTP 待ちから独立して所有し、自動で再削除しない。 [Git `builtin/worktree.c`](https://github.com/git/git/blob/v2.54.0/builtin/worktree.c#L1248)

## 確認する fixture

- 実 Git と現行の Landlock/seccomp で通常・dirty・locked・force、main/外部 repo の拒否を確認する。git common 由来の固定起動で通常の内部 `status` が成功し、他登録と refs、対象外 workspace/PTY が残ることを確認する。Git 成功前に workspace を閉じない。選択登録が残る checkout 失敗、登録のみ消える部分失敗、caller の応答待ち取消を既存 worker の結果で区別する。
- 置換の test gate で、起動前の差替えは拒否、起動後の非空差替えでは内部のファイルを読取り・削除せず成功を返さないことを確認する。親ルールの上限は、同一親の空ディレクトリの `rmdir` だけ通り得ることと、外部ファイルの読取り・書込み・削除と外部階層の `rmdir` が拒まれることを sandbox fixture で検査する。Landlock が使えない環境は現行どおり unavailable。

## 確認時の workspace 証拠

一覧の不透明 revision は Git inventory と各 checkout の device/inode に加え、一覧の path と cwd が一致する workspace の現行文書（UUID・tab・pane 等）と各 pane の run ID を含む。削除前に hub 上で再計算し、同じ cwd の workspace が閉鎖・再作成されて UUID や run が変わっていれば Git を起動しない。Git 確定後にのみ、確認済みの先頭一致 workspace を既存の CAS 保存・終了経路へ渡す。受理済み処理の待ち手が切れても hub が所有する。Git 結果不明、または確定後の close 不明はそれぞれ専用の応答とし、自動再送しない。

Git 起動前に、同じ cwd の workspace を閉じる変更を既存 `State::plan_edit` で先に計画する。app/view の保護などで計画が拒否されれば Git は始めず `target_changed` 等を返す。Git 確定後はその計画と元文書を既存 CAS 経路に一度だけ渡す。事前計画の成功はその後の保存・プロセス終了の成功を保証せず、その失敗は `removed_close_unknown` として扱う。

削除後の成功証拠は、Git exit 0 と target/admin path の欠落だけではなく元の pinned FD の links==0を要求する。元dirが別名へ移されて残る場合を成功にしない。対象親/commonはidentity不変。adminParentは同identityで残存するか、Gitが空dirを後処理で消した元FDのlinks==0とpath欠落であることを確認する。
