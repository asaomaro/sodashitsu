# 調査 — コミット済みGit差分

## 調査の問い

- 既存のGit履歴と同じ認証・範囲・実プロセスを保ちながら、実コミットと任意のファイルに限定するにはどうするか。
- ルート、空コミット、マージ、サブディレクトリでGitが返す構造を確かめる。

## 事実と試行

- Node版の `packages/server/src/workspace/WorkspaceTools.ts` の `git-diff` は完全なコミットSHAを受け、 `git show` の差分を返す。作業ツリーのdiffと未追跡ファイルは別の分岐。 `docs/workspace-tools.md` は作業ツリーとコミットの両方を利用者の範囲として説明する。
- `git cat-file --batch-check=%(objectname) %(objecttype)` は、入力の対象を1行ずつ分類する。未知のクエリは入力文字列と `missing` を返す。40文字の文字列をSHA-256リポジトリで短縮として扱うことがあるため、返された完全IDと送ったIDを比較することが必要。指定ファイルの型は `<oid>:<path>` と `<oid>^1:<path>` で照会でき、rootの第一親はmissingとなる。危険な外部ファイルへ向くシンボリックリンクは追わない既定を使う。 [Git cat-file](https://git-scm.com/docs/git-cat-file#_batch_output)
- 隔離したGit 2.43で実コミット、tree、ファイルblob、未知ID、rootの存在しない第一親を照合した。 `git --git-dir=. --bare --literal-pathspecs show --format= --root --no-color --no-notes --no-show-signature --no-ext-diff --no-textconv --no-renames --diff-merges=first-parent --patch --relative=folder/ <oid> -- folder` は、マージの第一親から加わった `folder/extra` を `a/extra` / `b/extra` として返し、他フォルダの内容を出さない。他フォルダだけを変更したコミットは空、最初のコミットは追加パッチになった。 [Git show](https://git-scm.com/docs/git-show)
- `crates/workspace-files/src/values.rs::FilePath` は既に相対ファイル名を定義する。文字数上限4096、空、.、..、管理用.git、バックスラッシュ・コロン・制御文字を拒否する。差分の入口で型を再利用できる。フォルダとファイルの区別は実コミットのGit object情報に基づく。
- `runtime/git_history/{mod,repository,broker,process}.rs` は通常のCallerGrant、PJ設定世代、最寄り.gitの物理FD、専用2枠・8秒、停止後の実回収、固定Git環境、Landlock、外部メタデータの拒否を提供する。git show用の別枠を作ると操作全体が同じ上限を共有しない。
- 検証用のbatch-checkに渡す合成の照会は相対パスの上限で数KiBから数十KiBになり得る。blockingなpipeへの事前書込みはGit側が止まったときに待機し続ける可能性がある。同じプロセスを所有してから送る経路か、匿名の有限メモリFDを使う選択がある。 `nix::sys::memfd::memfd_create` は既存のLinux nixのfs機能で利用できる。

## 実装アンカーと注意

- `crates/protocol/src/git_history.rs::oid` で完全IDと可視テキストを検証済み。差分の本文はTabとLFを保持する別の整形が必要。
- `crates/workspace-files/src/{codec,requests,values}.rs` が利用者入力の重複/余分な欄、パスとUUIDの検査を持つ。
- `runtime/git_history/repository.rs::Repository` のFDとリポジトリ内prefixを、固定引数の二つの読取りの双方に使える。採用時の同じ物理検査と現在世代は共通のまま保持する。
- `runtime/git_history/process.rs::collect_child` はリーダーとグループ停止、1MiBを所有する。二回のコマンドを直列に走らせる場合も同じContextを保持する。
- `runtime/http/files.rs` と `runtime/http/files/git.rs` は通常ログインのGit入口とキャッシュなしの定形エラーを提供する。パスの検査はGitに委ねず、引用やエラー診断の本文をブラウザへ渡さない。

## 実ファイル種別の追加確認

通常のgitlinkは参照対象をsuperprojectに保持しない場合がある。cat-fileのパス照会がmissingでも、ls-treeではモード160000とそのIDを返す。単一ファイルの判定ではobjectの存在とは別に、選択コミットと第一親のls-treeで元のエントリを確かめる。 [Git ls-tree](https://git-scm.com/docs/git-ls-tree)
