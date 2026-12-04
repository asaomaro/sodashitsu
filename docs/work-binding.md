# 現在の会話に作業先を固定する

Linuxの同じRustサーバー上で、Claude CodeまたはCodexの会話にプロジェクトを固定できます。対象ワークスペースのプロジェクトフォルダを先に設定し、会話の開始・再開を[公式フック](agent-reports.md)から報告してください。メモは[固定先の専用領域](work-memory.md)へ保存します。

## 通常CLI

通常ログインの `SODA_SESSION` とサーバーURLを使います。元の `--workspace`、`--pane`、`--run` は会話が動く側の完全な小文字UUIDです。固定先だけを `--target-workspace` で指定します。以下の共通オプションを各コマンドに付けてください。

```sh
--url "$SODA_URL" --workspace "$WORKSPACE_ID" --pane "$PANE_ID" --run "$RUN_ID"
```

必要な場合は `--ca-file /absolute/ca.pem` も付けます。初回固定は次の順です。

```sh
sodactl workspace binding status <共通オプション>
sodactl workspace binding prepare set --target-workspace "$TARGET_WORKSPACE_ID" --expect-revision none <共通オプション>
sodactl workspace binding set --confirm "$CONTEXT_ID" --target-workspace "$TARGET_WORKSPACE_ID" --expect-revision none <共通オプション>
```

`prepare` の `result.project.path`、元のUUID、期待する版を確認し、返った `result.context_id` を `--confirm` に渡します。準備と確定は同じログインセッションなら別のCLIプロセスで実行できます。固定先を変更する場合は `none` の代わりに現在の `revision` を両方へ渡します。

解除も現在の版を確認してから準備・確定します。古い会話や存在しなくなった固定先の情報も、現在の元ペインのrunと照会した版から解除できます。

```sh
sodactl workspace binding prepare clear --expect-revision "$REVISION" <共通オプション>
sodactl workspace binding clear --confirm "$CONTEXT_ID" --expect-revision "$REVISION" <共通オプション>
```

成功は標準出力に `{ "phase": "prepared|committed|observed", "result": ... }` のJSON1行です。失敗は標準エラーに `phase`、`code`、既知の元や版を含む `known` を返します。終了コードは成功0、入力不正2、認証拒否3、その他1です。送出後の認証拒否・応答断では `phase:unknown` になる場合があります。終了コードだけで未実行とは判断せず、`status` で実際の状態を確認してください。変更は自動再送しません。

## 状態と再開

| status | 意味 |
| --- | --- |
| unbound | 固定なし。revisionはnull。 |
| awaiting_report | 固定があり、現在のrunの会話報告を待っている。 |
| ended | 固定があり、会話終了の報告が届いた。 |
| stale | 会話、PJ設定、またはディレクトリ実体が固定時と一致しない。 |
| bound | 現在の会話と固定先を確認できた。 |

`report_state` と `engine` は現在の会話報告を表し、`stale_reason` は古くなった理由を表します。有効な固定だけに `target_workspace_id` を返します。

固定はペインごとに1件です。通常再起動後はペインを起動し、同じ会話を再開・報告すると保存済みの版を確認できます。同じパスに別ディレクトリを作った場合は再指定が必要です。Linuxのファイルハンドルを取得できないファイルシステムでは新規固定を `work_unsupported` で拒否し、既存の固定は `stale` と表示します。

## HTTP

通常ログインCookieと `Content-Type: application/json` を付けて `POST /api/v1/work/binding` へ送ります。共通項目は `workspace_id`、`pane_id`、`run_id`、`connection_id` です。通常CLI相当の呼出しは `connection_id:null`。通常TUIは同じセッションが所有する現在の管理WebSocket接続IDを使います。

| action | 追加項目 |
| --- | --- |
| read | なし |
| prepare | intent:set/clear/memory、expected_revision。setだけtarget_workspace_id。 |
| set | context_id、expected_revision、target_workspace_id |
| clear | context_id、expected_revision |
| check | context_id、expected_revision。memory用の現在性を確認。 |

初回setだけ `expected_revision:null`、それ以外は現在の版のUUIDです。メモ用prepareは `intent:memory` と現在の固定版を渡します。応答の確認IDは発行時の元会話・用途・版・必要なPJ実体に束縛されます。準備後に対象が交代した場合は準備からやり直してください。

確認IDの期限は最大5分、保持は全体128件・セッション16件です。set/clearでは確定時に1回だけ消費します。他のセッション、期限切れ、使用済み、失効した接続の確認IDは404、同じ所有者の対象や版の不一致は409です。確認IDだけで認証はできません。

要求本文は1KiB、通常応答は1KiB、PJパスを含むprepare応答は64KiBまでです。処理は同時4件、受付後の期限は5秒です。503 `work_binding_outcome_unknown` など確定できない結果は再照会してください。機器をまたぐ固定、会話本文の転送はこの操作の対象外です。利用者の実Claude/Codexアカウントを使ったフック発火は未検証です。
