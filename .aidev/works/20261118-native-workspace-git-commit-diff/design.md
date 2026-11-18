# 設計 — 現行PJのコミット差分

## 入出力と現在性

- `POST /api/v1/files/git-commit-diff` は通常ログイン専用のJSON入口。 `workspace_id`、`commit_id`、`path` の3欄をすべて必須にする。対象の完全な小文字UUID、40または64桁の小文字オブジェクトID、安全な単一の `FilePath` を使用する。 `path: null` はPJ全体。本文は16KiB、余分・重複欄を拒否する。絶対パス、既存の相対名の制約に反する文字、短縮SHA、ブランチ名などは受け付けない。（AC1、AC2、AC3）
- 既存Git履歴と同じ実CallerGrantとworkspace設定の検査を使う。現在PJの実FD、最寄り.git、その前後の再照合、登録時のPJ世代、ログアウト、ブリッジ拒否を同じBrokerとHTTP手段で維持する。リポジトリの外部ストレージ拒否とLinuxの子用ファイル制限を二つのGitコマンドにも適用する。（AC2、AC4）
- 応答はversion 1、workspace_id、commit_id、status、patch。statusは `diff`、`not_repository`、`commit_not_found`、`not_commit`。 `diff` の空patchは変更なし。指定パスが選択コミットまたは第一親でツリーやサブモジュールの場合は `409 git_path_not_file`。失効・期限・出力上限・非対応は履歴と同じ定形エラーとし、 `Cache-Control: no-store`。Gitの診断、パスの実体やコマンドを応答へ出さない。（AC1、AC2、AC3、AC4）

## 実コマンド

- 既存のGitコマンド用の固定環境と `--git-dir=. --bare --literal-pathspecs --no-pager --no-replace-objects` を使う。子のcwdは検証した.gitに固定する。最初に `cat-file --batch-check=%(objectname) %(objecttype)` で完全なcommit IDを照合する。返された完全IDと入力を比較してSHA-256に対する短縮解決を拒否する。型はcommitだけを採用する。（AC2、AC3）
- pathがある場合は同じ型照会に `<oid>^1` を加え、実第一親のIDも確認する。入力には改行のない有界な照会だけを用意し、メモリFDを初期化して有限の標準入力を渡す。返答の行数、型と完全ID、Gitのmissing行がその照会に対応することを検証する。PJの固定prefixにつないだ単一パスを、選択コミットと存在する第一親の `ls-tree --full-tree -z` のリテラルpathspecに渡し、パスとモード、型、完全IDを照合する。treeとgitlinkは参照先のobjectの有無に関係なく拒否する。表示は空も含めて実Gitで確定する。浅い境界やローカルgraftsで親の判定が変わらない環境を照会と表示の両方に使い、必要な親がない場合はGitの定形エラーとする。git symlinkは管理されたblobの内容として表示し、リンク先を辿らない。（AC2、AC3、AC4）
- 検証後、 `show --format= --root --patch --diff-merges=first-parent --no-show-signature --no-notes --no-color --no-ext-diff --no-textconv --no-renames` とGit用の固定表示引数、完全OID、 `--` の順で渡す。プロジェクト以下に絞るリテラルpathspecと、部分PJでは `--relative=<prefix>/` を使う。リポジトリ直下全体はpathspecを付けない。ルートは空からの差分、マージは第一親からの差分とする。コミットに記録されたgitlinkはローカルの無視設定にかかわらず全体の短い形式に含める。renameは削除と追加として表現し、バイナリは通常のGitの差分表示だけを使用する。（AC1、AC2、AC3）
- raw stdoutの最大1MiBと、整形後のJSON最大3MiBを個別に検証する。差分のLFとTabを保持し、それ以外の端末制御文字と不正UTF-8を置換する。一要求のGitコマンドは最大4本とし、履歴と同じ専用2枠、同じ8秒の絶対期限とContextで順に実行する。一つずつ実プロセスを止め回収してから次へ進む。処理全体の物理PJと認証の再確認まで枠を保持し、切断とshutdownで実回収する。（AC3、AC4、AC5）

## 依拠する事実と検証

batch-checkのmissing行、ルートと第一親、サブディレクトリ名の除去は [調査](research.md) の実Git試行に基づく。通常セッションと子プロセスの安全境界は `runtime/git_history/{mod,broker,repository,process,process/confinement}.rs`。既存の厳密なJSON/相対ファイル名は `crates/workspace-files/src/{codec,values}.rs`。

- AC1は実Gitの最初・空・通常・マージ、追加・変更・削除・バイナリとGitファイル不変。
- AC2は別PJ・移動・内容リンク、匿名と実ブリッジ、余分なパス・ref、Landlockと通信拒否。
- AC3はSHA-256、異なる幅、欠損・blob、単一ファイルとフォルダ・submodule、tab/LFと制御文字。
- AC4は履歴と相互に使う枠、2コマンド目への残時間、切断・期限・停止、実PTYと上限。
- AC5は独立した配布用起動、負対照、既存履歴の実回帰、独立レビューと利用手順。
