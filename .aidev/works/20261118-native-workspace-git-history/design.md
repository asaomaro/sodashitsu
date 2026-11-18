# 設計 — 現行プロジェクトの Git 履歴

Rustサーバーが、認証されたワークスペースのプロジェクトに対応する通常のローカルGit履歴を構造化して返す。システムGitは履歴を読み取り、Rustが対象・上限・子プロセスの終了を所有する。

## HTTPと実行対象

- `POST /api/v1/files/git-history` は通常ログインと厳密な `application/json` を使う。入力は `workspace_id` の完全な小文字UUIDのみ。既存workspace-filesの `ScopeRequest` とCallerGrant/PJ世代を使い、通常ログインを持たない要求とブリッジを入口とサービスの両方で拒否する。クライアントの任意パス・コマンド・引数・リポジトリパスを受け付けない。ボディ最大1KiB。返答には `Cache-Control: no-store` 。採用時に同一サーバーのCallerGrantと現在PJを再検査する。（AC1、AC2）
- PJの設定パスと実ディレクトリを照合する。FDで固定したプロジェクトから、最大64個の親候補にある最も近い通常の `.git` ディレクトリを選ぶ。選択時と採用前にPJ、各候補の名前・実体、最寄り印、選んだ.gitの名前・FD、PJ設定の世代を再検査する。途中で見つけた.gitファイル、リンク、共通メタデータ先が別に設定された.gitディレクトリは追跡せず、その状態は `unsupported` とする。確かめられない上限・I/Oは固定エラー。bare、linked worktree、submodule、遠隔側は後続。（AC2、AC3）
- 実行するのは固定の `git log`。Linuxで、検証した.gitのFDを開いたまま、Rustの `Command::current_dir` にプロセス自身のFDパスを指定する。 `--git-dir=. --bare` で対象を固定し、プロジェクトが部分フォルダの場合だけ、選んだ.gitの親ディレクトリ（作業ツリーのルート）からの相対pathspecをRustが算出して `--literal-pathspecs` と `--` の後へ渡す。ルートではpathspecを省き、空コミットを含む履歴を保持する。祖先をそのままCLIで再探索しない。（AC1、AC2）
- Gitの実行ファイルはサーバー起動時の絶対PATHから解決し、利用者がHTTPで差し替える入口を設けない。shellを経由しない。親環境を渡さず固定環境で実行する。pager・任意ロック・置き換えref・署名検証・notes・diff・textconvを無効にし、グローバル/システム設定を除く。 `GIT_ALLOW_PROTOCOL` の空allowlistと `GIT_NO_LAZY_FETCH=1` で、古いGitでも不足オブジェクトを通信から取得しない。本文やstderrをログに書かない。参照名は `--decorate-refs=refs/*` と `--decorate-refs=HEAD` で指定し、ローカルの除外設定に左右されない。（AC3、AC4）

- 共有ストレージ `objects/info/alternates` と標準外のオブジェクトディレクトリを拒否する。実Gitは子プロセスでのみLandlock ABI 3以上を適用し、開いた.gitを参照できる。起動に必要な信頼済みのシステムローダー、キャッシュとnullデバイスを許容する。ローダーの依存一覧にある共有ライブラリは、初回利用で同じ期限と子回収の経路を使って特定し、通常ファイル単位で許可する。別リポジトリへ向くファイルやディレクトリのリンクは、その参照先をGitから開けない。制約を準備できないLinuxではGit履歴の要求を非対応として返す。リポジトリのメタデータの走査を待機中に実行しない。（AC2、AC3、AC4）[Landlockのカーネル資料](https://kernel.org/doc/html/v7.1/userspace-api/landlock.html) [Gitのディレクトリ構造](https://git-scm.com/docs/gitrepository-layout)

## 取得結果とリソース

- `git log` は `--full-history --parents --topo-order --all --decorate=full --no-color -z` と固定の4欄（完全ID、親ID列、表題、装飾）。151件を要求し、最多150件を返す。親をGitのpathspecに対応した履歴として保持し、表示外IDは前後を確定しない外部参照として残す。SHA-1またはSHA-256の完全な小文字16進を許可し、混在や重複、フレームの破断は定形エラーにする。装飾はGitが生成した文字列を保持し、カンマで分解しない。表題と装飾の制御文字を置換し、無効なUTF-8は置換文字にする。HTTPは事実の構造化された結果だけを返す。実Gitのstdoutは1MiBを超えれば読み切らず終了し、完全な結果を採用しない。HTTP応答はJSONのエスケープを含め最大3MiB。（AC1、AC3、AC4）
- 返答はversion 1、workspace_id、status、commits、truncated。statusは `history` または `not_repository`。リポジトリが存在して未コミットならhistoryの空配列、最寄り.gitがない場合はnot_repositoryの空配列。各commitは `id`、 `parents`、 `subject`、 `decorations`。truncatedは151件以上で真。Git不在、非対応リポジトリ、失効、期限、上限は固定エラーとして区別する。（AC1、AC3、AC4）
- 認証とPJ入場後、最大2件の専用Blocking IOを使う。本文受領後の同じ絶対期限8秒を維持し、期限・クライアント切断・所有者停止で中止。Gitは個別のプロセスグループ、stdoutはノンブロッキング、有界の読み取り、stdin/stderrは破棄する。Gitの親PIDを回収する前に必要なグループ停止を行う。pipe EOF、リーダー終了、回収を確認した後に枠を返し、通常停止に接続する。アプリの他の操作を進めるHubやファイル操作の枠と分離し、定期監視やアイドル時のGit実行は行わない。（AC4）

## 依拠する既存の事実

実CallerとPJ世代は `runtime/files/inspection.rs`、 `runtime/panes/source.rs`、FDの検査は `crates/persist/src/file.rs`。実リーダーを保持してのグループ停止の実例は `runtime/machines/ssh/process.rs`。Gitの4欄、親関係、固定環境、実バイナリとFDの試行は [調査](research.md) を参照。

## 検証

- AC1: 実Gitで枝とマージを作成し、コミットの完全ID・親・表題・装飾を通常HTTPで確認。部分PJと対象外コミット、151件以上の切り詰めを確認する。
- AC2: 匿名・ブリッジとログアウト、別ワークスペース、余分なパスやargv、物理的なPJ/.gitの差替えと経路の破断を確認。最寄り.gitのリンクやファイルを拒否する。
- AC3: 空Git、非リポジトリ、tool不在、親環境の別リポジトリ指定、部分取得と外部処理を観測し、既存PJsとGitの情報を変更しないことを確認する。
- AC4: 1MiBと最長期限の上限、別PTY、子と孫の回収、出力制御・表示制御・資源枠を作業用プロセスで観測する。
- AC5: 隔離した実Rust・実Gitの起動、負対照、独立点検と最終レビュー、通常の参照手順を揃える。
