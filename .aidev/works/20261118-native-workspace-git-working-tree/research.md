# 調査 — Git の作業ツリーと index

## 参照した実装

Node版の `packages/server/src/workspace/WorkspaceTools.ts` の `git-status` はporcelain v1のNUL区切りを読み、Gitルートのprefixを外す。`git-diff` は `--cached` でステージ済みを選ぶ。未ステージの単一パスで空差分なら追跡情報を確認し、既存のファイル閲覧から未追跡の本文を作る。今回もこの利用場面を対象とする。Rust版の入出力は `crates/workspace-files/src/{requests,values,fs}.rs`、Gitの検証と所有は `runtime/git_history/{broker,repository,process}.rs`、ルートは `runtime/http/files/git.rs` に揃っている。

porcelain v1はリポジトリからの相対名を固定し、NUL出力は名前を引用しない。renameは2つのパスを持つため、部分PJで範囲外の説明を求めないよう `--no-renames` にできる。差分の `--cached` はHEADがまだなければ追加済みの全変更を示し、Gitの比較対象を明示できる。単一の未追跡は `ls-files --others --exclude-standard -z` の完全な名前照合で確認できる。[Git status](https://git-scm.com/docs/git-status) [Git diff](https://git-scm.com/docs/git-diff) [Git ls-files](https://git-scm.com/docs/git-ls-files)

## 実Git 2.43.0の一時リポジトリで確認したこと

- 作業ツリー用Gitはルートをcwdにすると、明示 `--git-dir`、`--work-tree` と部分PJのリテラルパスで正常に動いた。cwdを `.git` にすると同じpathspecで空になった。GIT_COMMON_DIRに相対 `.` を使うと作業ツリーへの移動後にHEADが読めなかった。
- 部分PJと `.git` だけにファイル・ディレクトリの読み取りを許すと、部分内のステージ済み・未ステージ差分は正しかった。変更一覧の未追跡走査はルートを開けず、上位 `.gitignore` を読めないため除外判定も変わった。ルートにディレクトリ一覧権限だけを付け、上位 `.gitignore` の実ファイルだけに読取りを加えると、部分内の `MM` と `??` は区別され、ignore対象は応答から外れた。兄弟ディレクトリの通常ファイル読み取りを許す必要はなかった。
- 実ルートとGitの物理ディレクトリを `/proc/self/fd/N` で渡した構成でも同じ結果だった。既存のclose-on-exec方式と子のcwd固定を活かし、Gitのコマンド行・作業ツリーの実ユーザー設定と規則の効き方を確認する。
- Landlockに加え、研究用にlibseccompで新規プロセス・スレッド・ソケットを拒否した。Gitが通常の変更一覧、差分と未追跡判定を返した。必須clean filterのある未ステージ比較は外部処理を起動する前にGitが失敗し、ステージ済みのパッチは読めた。製品のフィルターはカーネルAPIを直接使う設計が可能である。[Linux seccomp](https://docs.kernel.org/userspace-api/seccomp_filter.html)
- `git status` と `git diff` はファイルを追跡した時点の index と現在を比較する。追跡済みのシンボリックリンクはGitのリンク文字列として扱い、未追跡の本文は既存の `read_bounded` が物理ファイルと単一リンク、UTF-8を確認する。Gitの作業ツリーに実在するハードリンクは通常ファイルとして扱われるため、読み取り境界は物理PJ配下のディレクトリエントリで定義する必要がある。

## 実装アンカーと検証上の注意

- 既存GitとHTTPの枠・認証・再照合を再利用する。実作業ツリーの読み取り権限を過去履歴専用のGitに追加する必要はない。
- 子の読み取り範囲、prefix照合、応答整形を別に検証する。偽のps結果だけに頼らず、実Gitの変更でステージ済みと未ステージが異なる例、部分の隣の変更と上位ignore、通常と競合、何もないrepoを検証する。
- 作業ツリーでのその他の物理変更はGitそのものと同様にスナップショットではない。プロジェクトとリポジトリの現在性を照合し、未追跡の本文は既存手段で安定読取りと再照合を行う。
