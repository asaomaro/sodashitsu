# 作業先に残すメモ

Linuxの通常ログインから、Claude CodeまたはCodexの会話で[固定したプロジェクト](work-binding.md)にメモを保存できます。保存先は `.soda/agent-memory/<呼出元ペインUUID>/` です。同じ名前でもペインごとに独立しています。

## 通常CLI

共通オプションは `--url "$SODA_URL" --workspace "$WORKSPACE_ID" --pane "$PANE_ID" --run "$RUN_ID"`。元の会話が動く側のUUIDを指定し、必要なら `--ca-file` も付けます。通常ログインの `SODA_SESSION` を使います。

まず `workspace binding status` で有効な固定版を調べ、メモ用の確認IDを取得します。

```sh
sodactl workspace memory context --binding-revision "$REVISION" <共通オプション>
sodactl workspace memory list --context "$CONTEXT_ID" --binding-revision "$REVISION" <共通オプション>
sodactl workspace memory read MEMORY.md --context "$CONTEXT_ID" --binding-revision "$REVISION" <共通オプション>
sodactl workspace memory write MEMORY.md --context "$CONTEXT_ID" --binding-revision "$REVISION" --expect-version new <共通オプション> < note.txt
```

`CONTEXT_ID` は最初の `result.context_id`。同じ有効な確認IDは同じ固定版の一覧・読取り・明示保存に再利用できます。初回作成は `--expect-version new`、更新は読取りの `result.content_version` にある64桁小文字SHA-256を渡します。別のクライアントが更新した場合は409 `work_changed` なので、本文を読み直して編集を確認してください。入力は標準入力のUTF-8をそのまま扱い、CRLF・TAB・日本語を保存します。

成功とエラーのJSON、終了コードは[固定操作](work-binding.md#通常cli)と同じです。成功writeは `phase:committed`、read/listは `observed`、contextは `prepared` です。応答を失った場合は既知の元・固定版・名前を保存し、現在の固定確認、新しいcontext、同名メモの読取りの順で確認してください。同じ内容が存在しても、その書込みの成功を証明したことにはなりません。自動再送は行いません。

## HTTP

通常Cookieを付け、まず `POST /api/v1/work/binding` で `action:prepare`、`intent:memory`、`expected_revision` と元のworkspace/pane/run/connection_idを送ります。返った確認IDと同じ固定版を `POST /api/v1/work/memory` に指定します。

全メモ要求に `workspace_id`、`pane_id`、`run_id`、`connection_id`、`context_id`、`binding_revision` が必要です。通常CLI相当なら接続IDはnull、通常TUIは実管理接続IDを使います。

| action | 追加項目 | 結果 |
| --- | --- | --- |
| list | なし | ファイル名順のentries |
| read | name | 同名、text、content_version |
| write | name、text、expected_version | 公開した名前とcontent_version |

新規writeの `expected_version` はnull、更新はreadで得た版です。同じ本文なら版は維持し再書込みしません。一覧・読取りは未作成のメモ領域を作りません。通常再起動後は同じ会話を報告し、新たにcontextを取得して読み戻せます。会話が変わった場合は現在の会話から明示的に固定し直してください。

## 保存と上限

メモはUTF-8、1件256KiB、ペインごと200件まで。名前は半角英数字で始め、英数字・ドット・ハイフン・下線の128文字以内です。末尾ドット・OS予約名は拒否します。HTTP本文と応答は各2MiB、同時4件です。

ファイルと専用ディレクトリは実行ユーザーだけが読み書きできる権限を使います。リンク、特殊ファイル、権限の合わない領域、違う物理PJを拒否します。同じOSユーザーの外部プログラムが直接編集する場合は版の確認と置換の間に競合し得ます。通常APIの保存同士は同じ版から異なる更新を両方採用しません。

確定中の期限切れ、応答断、送出後401などでは結果が不明になる場合があります。再ログイン後の同名読取りは現在値の観測です。準備中に中断した残存物はメモ一覧や後の保存へ混ぜません。
