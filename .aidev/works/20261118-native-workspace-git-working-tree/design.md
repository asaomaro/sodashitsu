# 設計 — Git の変更状況と未コミット差分

## APIと応答

- `POST /api/v1/files/git-status` は完全な `workspace_id` だけを受け取る。応答はversion 1、workspace_id、`status`、`files`。statusは `changes` または `not_repository`。行はプロジェクトからの `path` とGitの2文字 `status`。未変更は `changes` と空配列。本文1KiB。（AC1、AC3）
- `POST /api/v1/files/git-worktree-diff` は `workspace_id`、`mode`、`path` の3欄を必須とする。modeは `staged` または `unstaged`。pathは `FilePath` か全体を示すnull。本文16KiB。応答はversion 1、workspace_id、mode、status、patch。statusは `diff`、`untracked`、`not_repository`。通常差分にはGitのpatch、未追跡は単一ファイルの本文をpatch欄に入れ、UIが見出し・表示形式を選べる。差分なしのときは空文字。（AC2、AC3）
- 両方で `Cache-Control: no-store`、通常ログインの現行Caller、現在のPJ世代、設定済みのPJのみ。余分・重複欄を拒否する。既存と同じエラー、上限、実行枠と期限を使う。状態行は最大2000件、子出力1MiB、JSON3MiB。状態行に対象外のprefix、非UTF-8、既存の相対名から外れるパス、未知のXY、同じパスの同種の重複があれば結果全体を定形エラーにする。内部パスとstderrを返さない。（AC1、AC3、AC4）

## 物理ディレクトリと子の権限

- 既存の `Repository::find/recheck` と共有Brokerを使用し、PJ、そこから最寄りのGitルートまでの祖先、`.git` を保持する。作業ツリー用Gitのcwdを検証したGitルートFDで固定し、物理メタデータと作業ツリーを明示する。コマンドの実行前後に所有者のContextと物理ディレクトリを再照合する。ルートが切替中なら結果を捨て、GitをCWDの自動検出に委ねない。（AC3、AC4）
- Landlockに既存の物理 `.git`、システムの実行に必要なファイルに加え、物理PJの `READ_FILE|READ_DIR` を設定する。部分PJのGitルートには `READ_DIR` だけを追加し、上位各ディレクトリの `.gitignore` と `.gitattributes` は、物理パスから確認した単一リンクの通常ファイルにだけ `READ_FILE` を付ける。当該ファイルの内容はGitの判定用に限る。Gitの管理外の兄弟ファイルのデータ読取りを許さない。子を起動した後も設定と指定祖先の現在性を確認する。追跡済みの作業ツリーに物理的に置かれたハードリンクはGitがそのエントリの通常ファイルとして扱う。本文として読む未追跡は既存入口に合わせて単一リンクを必須にする。（AC2、AC3、AC4）
- 既存の固定環境に、親プロセスの属性やexclude設定、FS monitorなどを継承しない指定を加える。作業ツリーを扱うGitだけはLandlock直後に子の仮想アドレス空間96MiBとCPU時間3秒を上限にし、seccompで新しいプロセス・スレッドとソケットの作成を拒否する。既存のOS資源制限がより厳しい場合は維持する。対応するLinux x86-64またはaarch64のABIだけを許し、制限できない環境は拒否する。Gitは読み取り専用、`GIT_OPTIONAL_LOCKS=0` とし、Git内部で必要な読み取りは1スレッドで動く設定を使う。必須外部filterのため比較が失敗した場合は定形エラーにする。（AC2、AC3、AC4）

## コマンドとフォールバック

- 変更一覧は `status --porcelain=v1 -z --untracked-files=all --no-renames --ignore-submodules=dirty -- <scope>`。部分ならGitルートからの固定prefix、全体なら `.`。正しいprefixを区切り文字まで比較し、変換したファイル名だけを返す。renameは追加と削除の別行とし、親が記録するgitlinkの変更は取得する。サブモジュール内部の未コミット変更は比較しない。同じファイルでステージ側の削除と作業ツリー側の未追跡が共存する場合は2行を保持する。埋め込みリポジトリを未追跡のディレクトリとして返す場合は、末尾のスラッシュでファイルと区別する。（AC1、AC3）
- 差分は `diff --no-ext-diff --no-textconv --no-color --no-renames --ignore-submodules=dirty` に固定の表示設定を付け、stagedなら `--cached`、部分は `--relative=<prefix>/` を使う。引数に作業モードとリテラルpathspecを与える。新規repoのstagedは空から比較される。未ステージの競合パッチは `--ours` により現在のブランチ側（index stage 2）と比較する。rawパッチの整形はコミット差分と同じ実装。単一パスでは同じGit呼び出しの `--raw -z --patch` が出す先頭のパスを解析し、指定と完全一致する行だけを受け付ける。ディレクトリのpathspecが複数または子ファイルに広がった場合は `409 git_path_not_file`。空の結果は差分なしとして扱う。（AC2、AC3）
- `unstaged`・単一パスで空patchの場合だけ `ls-files --others --exclude-standard -z -- <exact>` を実行し、Gitの応答が完全に同じ名前の1件であるときだけ、既存の `read_bounded` で開く。物理ディレクトリ展開、対象のリンク、バイナリ、複数名、不一致、途中の変更は既存のファイルエラーかGitの定形エラーで終了する。別要求で一覧を取っている間に作業ツリーが変わることは許容する。（AC2、AC3、AC4）

## 依拠する事実

ルートのcwd、通常のGit出力、部分PJに必要な読取り、外部filterの子生成と固定境界は [調査](research.md) の実Gitで確認した。単一パスの `--raw -z --patch` は実Git 2.43.0で見出しとパスのNULペアを返し、空のNULの後にパッチを返した。指定がディレクトリの例では配下のパスが複数出た。

## 検証

- AC1: 実Gitの空、MM、追加、削除、未追跡、競合で検証する。
- AC2: 全体と個別、二つの比較先、実バイナリ、無変更、外部filter停止、未追跡の安全な読取りで検証する。
- AC3: 部分の兄弟と祖先規則、無効な相対名、リンク、通常認証、ブリッジ、物理変更を観測する。
- AC4: 履歴と共通枠、同一期限、定形出力、停止と回収を検証する。
- AC5: 配布用の隔離起動、Gitの状態が変わらないことと負対照、独立レビューを記録する。
