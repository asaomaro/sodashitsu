# プロジェクトの Git 履歴

Linux で、ワークスペースに設定したプロジェクトの Git 履歴を通常ログイン済みのクライアントから参照できます。サーバーの起動環境にあるシステム Git、標準パスの glibc ローダー、Linux の Landlock ABI 3 以上が必要です。起動に必要な共有ライブラリは、Git履歴の初回利用時に特定します。Gitを更新してライブラリ構成が変わった場合はサーバーを再起動してください。プロジェクトがリポジトリのサブディレクトリの場合は、そのディレクトリに関係する履歴を返します。

## 履歴を取得する

`POST /api/v1/files/git-history` に通常ログインの Cookie と `Content-Type: application/json` を付け、ワークスペースの完全な UUID を送ります。

```json
{"workspace_id":"0452ef55-ed70-4f22-9fd7-0c2b457f8f2e"}
```

返答の `status` は `history` または `not_repository` です。未コミットのリポジトリは `history` と空の `commits` を返します。プロジェクトがリポジトリ直下にある場合は、空コミットも履歴に含まれます。各コミットには完全な `id`、`parents`、`subject`、Git が付けた `decorations` が入ります。参照名はローカルの除外設定にかかわらず表示します。表示対象外の親のIDも残ることがあります。上限は150件で、さらに履歴がある場合は `truncated` が真になります。

サーバーは最も近い通常の `.git` ディレクトリを使います。別のメタデータを指す linked worktree、submodule、リンク、共有オブジェクトを参照する `git clone --shared` は対象外です。Gitを実行する期限は最大8秒で、取得の標準出力は1MiB、JSON応答は3MiBまでです。不足オブジェクトを取りに行く接続は行いません。

| 結果 | 条件 |
| --- | --- |
| `401 authentication_required` | 通常のログインが無効 |
| `409 file_stale` / `git_changed` | 現在のプロジェクト設定を利用できない、または取得中に設定や実体が変わった |
| `409 git_unsupported` | Gitのメタデータの構成またはLinuxのファイルアクセス制限が対象外 |
| `413 git_limit` | Gitの出力またはJSON応答が上限を超過 |
| `429 file_busy` / `504 file_timeout` | 同時実行枠または期限に到達 |
| `503 git_unavailable` / `git_failed` | Gitが見つからない、または履歴を読み取れない |

Gitの変更状況、差分、Vue・TUIの表示、ブリッジの接続先の履歴は後続の範囲です。
