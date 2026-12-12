# sodactl

## ログイン・セッションと共通契約

通常管理コマンドは `--url` に検証済み HTTPS（専用 CA は `--ca-file` に絶対パス）または loopback HTTP を指定します。非 loopback の平文 HTTP は接続前に拒否します。

```sh
export SODA_SESSION="$(SODA_TOKEN="$TOKEN" sodactl login --url "$SODA_URL")"
sodactl session --url "$SODA_URL"
sodactl state --url "$SODA_URL"
sodactl logout --url "$SODA_URL"
```

- `login` は `SODA_TOKEN`（43 文字の base64url 秘密鍵）を読み、成功時は新しい 43 文字の `SODA_SESSION` 値を標準出力へ 1 行返します。
- その他の HTTP/WS 管理コマンドは `SODA_SESSION` を読み、成功時は標準出力へ JSON 1 行（`agent integrations` の `--json` 省略時など表形式指定コマンドを除く）を返します。`logout` 後の旧セッションは直ちに失効し、以降の呼出しは認証拒否となります。
- 失敗時の標準出力は空で、標準エラーに JSON 1 行のエラーを返します。共通の終了コードは成功 `0`、実行時エラー・観測不能 `1`、引数・URL・入力形式の誤り `2`、認証拒否 `3` です。

## 稼働中の拡張を管理する

通常ログインの `SODA_SESSION` と `--url` を指定します。専用 CA を使う HTTPS では `--ca-file` に絶対パスを渡せます。

```sh
sodactl ext list --url "$SODA_URL"
sodactl ext log user:my-extension --url "$SODA_URL"
sodactl ext restart my-extension --url "$SODA_URL"
sodactl ext reload --url "$SODA_URL"
```

`log` と `restart` の対象には一覧の完全な key または id を指定します。完全一致する key を優先し、id は一致する拡張が一つの場合に選びます。`reload` の完了は設定の読込処理の完了であり、拡張が起動した保証ではありません。

成功時は標準出力に `{"phase":"observed","result":...}` を JSON 1 行で返し、終了コードは 0 です。失敗時は標準エラーに `phase` と `code` の JSON 1 行を返します。`not_sent` は引数・接続設定・対象の問題で終了 2、`rejected` は明示的な認証・HTTP 拒否で終了 3、`unobserved` は観測できない場合で終了 1 です。変更要求後の HTTP 503、切断や不正な応答は `outcome_unknown` です。自動再送せず、次の操作の前に一覧と必要なログを確認してください。標準出力への書込み中に配管が切れるなど OS の書込みが失敗した場合、出力の一部が残ることがあります。

拡張の登録や実行の条件は[拡張ホスト](extensions-host.md)を参照してください。

## 通常セッションでワークスペースと PJ を使う

通常ログインで得た `SODA_SESSION` と `--url` を指定します。HTTPS で専用 CA を使う場合は `--ca-file` に絶対パスを渡します。ID はすべて省略しない完全な UUID です。PJ はサーバー上の絶対パスを明示し、現在の作業ディレクトリから推測しません。

```sh
sodactl workspace list --url "$SODA_URL"
sodactl workspace create --cwd /absolute/work --shell /bin/sh --url "$SODA_URL"
sodactl workspace rename --workspace "$WORKSPACE_ID" --label "作業" --url "$SODA_URL"
sodactl workspace close --workspace "$WORKSPACE_ID" --confirm "$WORKSPACE_ID" --url "$SODA_URL"
sodactl workspace project get --workspace "$WORKSPACE_ID" --url "$SODA_URL"
sodactl workspace project set --workspace "$WORKSPACE_ID" --path /absolute/project --url "$SODA_URL"
sodactl workspace project clear --workspace "$WORKSPACE_ID" --url "$SODA_URL"
sodactl workspace project operation --operation-id "$OPERATION_ID" --url "$SODA_URL"
```

`close` は同じ完全 ID の確認が必要です。PJ 変更の結果を確認できなかった場合は返された operation ID で照会し、自動再送しません。終了の Busy では一部のペインが停止している場合があるため、workspace 一覧を確認します。

### ワークスペースの整理（手動グループ・順序・折り畳み）

```sh
sodactl workspace organize list --url "$SODA_URL"
sodactl workspace organize group-create --label "作業" --url "$SODA_URL"
sodactl workspace organize group-rename --group "$GROUP_ID" --label "本番" --url "$SODA_URL"
sodactl workspace organize collapse-group --group "$GROUP_ID" --url "$SODA_URL"
sodactl workspace organize expand-group --group "$GROUP_ID" --url "$SODA_URL"
sodactl workspace organize move-group --group "$GROUP_ID" --direction next --url "$SODA_URL"
sodactl workspace organize set-membership --workspace "$WORKSPACE_ID" --expect-group none --group "$GROUP_ID" --url "$SODA_URL"
sodactl workspace organize set-membership --workspace "$WORKSPACE_ID" --expect-group "$GROUP_ID" --group none --url "$SODA_URL"
sodactl workspace organize move-workspace --workspace "$WORKSPACE_ID" --expect-group "$GROUP_ID" --direction previous --url "$SODA_URL"
sodactl workspace organize group-delete --group "$GROUP_ID" --url "$SODA_URL"
sodactl workspace organize group-delete --group "$GROUP_ID" --confirm "$GROUP_ID" --expect-label "本番" --expect-members "$WORKSPACE_ID" --url "$SODA_URL"
```

すべての ID は省略しない完全な UUID です。`--expect-group` / `--group` は未所属を `none` で指定します。`group-delete` は `--confirm` 省略時に削除対象と所属ワークスペース一覧をプレビューし、確定時は `--confirm`・`--expect-label`・`--expect-members`（カンマ区切りの完全 UUID 列、所属なしは `none`）の完全一致を照合します（削除後もワークスペース自体は残り未所属末尾へ移ります）。応答を確認できなかった場合は `OutcomeUnknown` を返し自動再送しません。`workspace organize list` で現在状態を確認してください。終了コードは成功 0、入力不正 2、認証拒否 3、その他 1 です。

### 規約・スキルの参照

```sh
sodactl workspace project get --workspace "$WORKSPACE_ID" --url "$SODA_URL"
sodactl workspace reference list --workspace "$WORKSPACE_ID" --kind codex --url "$SODA_URL"
sodactl workspace reference read --catalogue-id "$CATALOGUE_ID" --item-id "$ITEM_ID" --url "$SODA_URL"
sodactl workspace reference read --catalogue-id "$CATALOGUE_ID" --item-id "$ITEM_ID" --path references/example.md --url "$SODA_URL"
```

通常ログインの `SODA_SESSION` と `--url` を指定し、HTTPS の専用 CA は `--ca-file` に絶対パスで渡します。ID はすべて完全な UUID です。`project get` で設定 PJ を確認し、`list` の `result.catalogue_id` と候補の `id` を `read` に指定します。PJ の確認と一覧は別時点の観測です。種別は `codex` または `claude`、`--path` を省くと本文、指定すると選択したスキル内の相対資料を読みます。同じ URL と通常セッションを使ってください。

成功時は標準出力に `{"phase":"observed","result":{...}}` を1行返します。`result` は検証済みの一覧または読取り結果で、デコードした本文の UTF-8 と `version` の SHA-256 を照合できます。失敗時の標準出力は空で、標準エラーに `phase`（`not_sent` / `rejected` / `unobserved`）、有限の `code` と確認済み ID の `known` を JSON 1行で返します。終了コードは成功 0、引数・ローカル入力の誤り 2、認証・通常アクセスの拒否 3、その他 1。完了前の Ctrl+C は通常の OS 中断となり、シェルでは通常 130 です。

一覧は最大15分で失効し、同じセッション・PJ・種別で再取得すると古い一覧は使えなくなります。期限や PJ、ファイルの変更を示す拒否では設定を確認して一覧を取り直し、候補を選び直してください。候補は読取り専用であり、利用や実行の許可を意味しません。出所・上限・画面操作は[規約・スキルの参照](work-inspection.md)を参照してください。

### ファイルと Git

```sh
sodactl workspace file scope --workspace "$WORKSPACE_ID" --url "$SODA_URL"
sodactl workspace file list --workspace "$WORKSPACE_ID" --path src --url "$SODA_URL"
sodactl workspace file search --workspace "$WORKSPACE_ID" --query TODO --mode text --case-sensitive --url "$SODA_URL"
sodactl workspace file read --workspace "$WORKSPACE_ID" --path src/main.rs --url "$SODA_URL"
sodactl workspace file save --document-id "$DOCUMENT_ID" --url "$SODA_URL" < edited.txt
sodactl workspace file status --document-id "$DOCUMENT_ID" --url "$SODA_URL"
sodactl workspace git status --workspace "$WORKSPACE_ID" --url "$SODA_URL"
sodactl workspace git history --workspace "$WORKSPACE_ID" --url "$SODA_URL"
sodactl workspace git show --workspace "$WORKSPACE_ID" --commit "$COMMIT_ID" --path src/main.rs --url "$SODA_URL"
sodactl workspace git diff --workspace "$WORKSPACE_ID" --staged --path src/main.rs --url "$SODA_URL"
```

`list` と `search` の `--path` は省略すると PJ 直下、検索 `--mode` は `name` または `text`、`--case-sensitive` 省略時は大小を区別しません。read の `result.document_id` を保存・照会に使います。保存は標準入力の UTF-8 を最大 512 KiB まで一度だけ送り、`--workspace` や `--path` で保存先を変更できません。次の保存には明示的な再読込で新しい文書 ID が必要です。Git の commit は完全な 40 桁または 64 桁の小文字 hex、diff は `--staged` がなければ unstaged です。

成功と有効な status 観測は標準出力に JSON 1 行、失敗は標準エラーに JSON 1 行です。終了コードは成功 0、入力不正 2、認証拒否 3、その他 1。保存は `saved` または `accepted` なら成功、`rejected`・`partial`・`unknown` は失敗です。失敗 JSON の `document_id` と `result.receipt`（検証済みの場合）を保管し、同じ認証セッションで `status` を照会してください。応答喪失で receipt がなくても既知の ID は返ります。追跡 ID は別のログインセッションへ引き継がれず、保存は自動再送されません。[ファイルの制限と状態](workspace-files.md)

これらの `workspace file` / `workspace git` は通常セッションの操作です。ペイン内の担当用 `work file` / `work git` は別の入口です。

## 現在の担当とペインの利用状況を読む

通常ログインのセッションを環境変数 `SODA_SESSION` に設定して使います。ワークスペース、ペイン、現在の実行の完全なUUIDを指定してください。

```sh
sodactl agent get --url "$SODA_URL" --workspace "$WORKSPACE_ID" --pane "$PANE_ID" --run "$RUN_ID"
sodactl agent usage --url "$SODA_URL" --workspace "$WORKSPACE_ID" --pane "$PANE_ID" --run "$RUN_ID"
sodactl agent subagents --url "$SODA_URL" --workspace "$WORKSPACE_ID" --pane "$PANE_ID" --run "$RUN_ID"
```

`get` は指定した実行の担当と観測時刻を返します。`usage` はLinuxサーバーが会話記録から確認できるペインごとの使用量、`subagents` は同じ実行から報告されたサブエージェントの件数と一覧を返します。HTTPSで専用の認証局を指定する場合は `--ca-file` に絶対パスを渡します。 [担当の観測](agent-observation.md) [利用量の数え方](agent-usage.md)

成功は標準出力にJSONを1行返し、終了コードは0です。失敗は標準エラーにJSONを返します。対象の消失や実行交代、通信・応答の失敗は1、引数の誤りは2、サーバーの認証拒否は3です。実行交代はエラー名 `AgentRunChanged` で確認できます。

## 空いている端末で担当を起動する

`SODA_SESSION` を設定し、`sodactl agent start PANE --engine qwen --name worker --url "$SODA_URL"` のように起動します。固定23種と実行名、引数・準備確認・名前の扱いは[担当の起動](agent-observation.md#空いている端末で担当を起動する)を参照してください。準備が不明または期限切れでも、確認済み書込みと確定した名前は保持されます。自動再送せず現在の状態を確認してください。

## ローカルのエージェントへキーを送る

Linuxサーバー上で稼働中のエージェントを対象に、通常ログインの `SODA_SESSION` を使います。`TARGET` は端末ペインの完全UUIDか4文字以上の一意な先頭部分です。

```sh
sodactl agent send-keys "$PANE_ID" y enter --url "$SODA_URL"
```

キーは1〜256個です。文字、`enter`、`escape`、`up` などの名前や `C-c` のような修飾を使えます。キー列全体を先に検証し、現在の実行と担当を確認したうえで送ります。現在の呼出し元ペインを確認できたときは、そのペインへの送信を拒みます。HTTPSの専用認証局は `--ca-file` で指定できます。

全バイトを書き込めた場合に限り、標準出力へ `{"ok":true,"pane_id":"…"}` を返して終了0になります。失敗時は標準エラーのJSONを確認してください。引数は終了2、認証拒否は終了3、その他は終了1です。`InputNotSent` は送信前、`InputUnwritten` はサーバーでの書込み前、`PartialInput` は一部の書込み、`OutcomeUnknown` は結果を確認できなかった場合です。

## 監督役として承認待ちに返答する

連携グラフで「返答まで任せる」を選んだ線の監督役が、Linux端末へ届いた案内のIDを使います。案内が完全に届いてから60秒間、現在の同じ承認待ちに一度だけ返答できます。CodexとClaudeの現在の選択画面で確定と取消を確認できるときに、案内へ応答方法を表示します。

```sh
sodactl agent reply-approval "$REQUEST_ID" approve
sodactl agent reply-approval "$REQUEST_ID" cancel
```

案内を受け取ったペインで、どちらか一方を実行してください。実際に一バイト書き込めた場合は、終了0で `{"ok":true,"request_id":"…","decision":"approve"}` を返します。引数は終了2、ペイン資格の拒否は終了3、その他は終了1です。`ApprovalUnavailable` は案内が失効したか、現在のペインから利用できない場合です。`InputNotSent`、`InputUnwritten`、`OutcomeUnknown` は送信前、書込み前、結果を照合できなかった場合を区別します。結果が不明なら元のペインで状態を確認してください。

## ローカルグラフの設定と配送履歴

通常ログインのセッションを環境変数 `SODA_SESSION` に設定します。専用の認証局を使うHTTPSでは、`--ca-file` に絶対パスを渡せます。

```sh
sodactl graph show --url "$SODA_URL"
sodactl graph show --json --url "$SODA_URL"
sodactl graph history "$LINE_ID" --limit 10 --json --url "$SODA_URL"
sodactl graph history --url "$SODA_URL"
```

`show` は設定の改訂、全体の停止状態、ワークスペース・タブ・ペイン、線の向きと規則を表示します。同じ接続で先に線の設定を取得し、次に現在の構成を取得します。後から取得した構成に両方の端末がある線を表示し、停止中の端末も含めます。JSONは `revision`、`paused`、`workspaces`、`links` を返します。

`history` は新しい順に配送結果を表示します。時刻 `at_ms` はUTCのUnixミリ秒です。線は完全UUIDか4文字以上の一意な先頭部分で指定します。省略時は現在のローカルグラフ全体の履歴を読みます。指定した完全UUIDに履歴がなければ空の結果が返ります。各線の最新50件が保持されます。`--limit` は1〜6400件で、既定は6400件です。返信のバイト上限に達すると取得件数が少なくなることがあります。表では本文を80文字以内で表示し、JSONの `runs` にはサーバーが返した本文のプレビューを含めます。

`show` と `history` は成功時に終了0です。失敗時の標準出力は空で、標準エラーにJSONを返します。通信、不正応答、先頭部分が一致しない `GraphLinkNotFound`、複数に一致する `GraphLinkAmbiguous` は終了1、引数や資格情報の形式不正は終了2、認証拒否は終了3です。

同じ通常セッションでローカルの線を設定できます。

```sh
sodactl graph link add "$FROM_PANE" "$TO_PANE" --kind trigger --url "$SODA_URL"
sodactl graph link set "$LINE_ID" --on blocked --no-output --limit 5 --url "$SODA_URL"
sodactl graph link pause "$LINE_ID" --url "$SODA_URL"
sodactl graph link resume "$LINE_ID" --url "$SODA_URL"
sodactl graph link rm "$LINE_ID" --url "$SODA_URL"
sodactl graph pause --url "$SODA_URL"
sodactl graph resume --url "$SODA_URL"
```

ペインと線は完全UUIDか4文字以上の一意な先頭部分で指定します。追加の両端はローカルの端末ペインで、停止中でも指定できます。種類は `trigger`（既定）、`supervise`、`approval` です。`trigger` は `--on done|blocked`、`--prompt TEXT`、`--output N` または `--no-output`、`--when-busy wait|skip` を指定できます。既定は `done`、本文「次の結果を確認して、続きの作業をしてください。\n\n{output}」（`\n` は改行）、出力80行、`wait` です。`approval` は `--mode notify|delegate`（既定 `notify`）と `--lines N`（既定40行）を指定できます。`supervise` に種類固有の設定はありません。共通の `--limit N` は既定10、範囲1〜100、出力行数は1〜500、本文はUTF-8で8192バイト以下です。`set` は線の種類を変えず、指定した項目だけを変更します。

個別の `link pause` と全体の `graph pause` はそれぞれ別の停止状態です。全体を再開しても個別停止中の線は停止したままです。保存した設定は、以後の条件に応じた自動配送に使われます。

変更操作は現在の版を読んで一度だけ更新し、成功すると標準出力に `{"phase":"observed","result":設定}` を1行で返します。終了値は成功0、引数・接続設定・対象指定の問題2、認証拒否3、通信・競合などその他の失敗1です。失敗時は標準エラーに `phase` と `code` のJSONを1行返します。`revision_conflict` は更新が拒否されたことを示します。`unobserved` は適用結果を確定できないため自動再送されません。`graph show` と `graph history` で状態と履歴を確認してから再操作を判断してください。標準出力への書込みが途中で失敗すると、一部のバイトだけが残ることがあります。

## 現在の端末ペインを分割する

Linux版の実行中の端末から、通常ログインの `SODA_SESSION` を設定して実行します。そこでコマンドを実行したペインを `right` または `down` に分割し、新しい端末を起動します。

```sh
sodactl pane split --current --direction right
```

成功時は `result` の `pane_id` と `run_id` に新しい端末と実行のIDを返します。引数の誤りは終了2、管理セッションの拒否は終了3です。送信後に結果を確認できなかった場合は `outcome_unknown` を返します。現在のペイン一覧で分割結果を確認できます。

## 監督役の端末に配下の一覧を届ける

Linuxの連携グラフで、配下のペインから監督役のペインへ「監督」の線を結びます。配下を増減すると、最後の構成変更から2秒後以降に一つにまとめて届けます。CodexまたはClaudeの現在の入力欄が待機状態になってから、名前、ペインID、分かるエージェント種別をその端末に送ります。全体や、その監督役のすべての線が一時停止中なら、再開まで案内を保留します。

一覧の全項目と現在の実行は `sodactl graph show --json` で確認できます。`sodactl graph history` には一回の配送結果を、その一覧に含まれた現在の各線に記録します。監督役の実行だけを変えた場合や同じ構成での通常再起動では、次に配下の構成を変えたときに案内します。

## ペインから質問する

起動中のペインで `sodactl ask --timeout 30000 < ./question.json` を実行すると、対応するブラウザーまたはLinuxの通常起動TUIに質問を表示し、標準出力に回答を返します。フォームには条件付きの質問、選択肢につける画像・音声・コード、回答前に読める成果物を指定できます。SSH接続先のファイルはそのペインの作業フォルダーを基準に読みます。 [フォームの例と結果の形式](pane-questions.md)

## ペインでパネルや帯を表示する

Linux版Sodashitsuで起動中のペインの端末から実行します。同じ実行で作った面を一覧・更新・閉鎖できます。ログイン操作は不要です。

```sh
sodactl display --features
sodactl display set progress --kind band --title "進捗" --size 32 --text "処理中"
printf '# 完了\n\n3 件を処理しました。\n' | sodactl display set result --format markdown
sodactl display list
sodactl display close progress
```

| コマンド | 入力と結果 |
| --- | --- |
| `set NAME` | `--kind panel\|band`、`--format text\|markdown\|html\|script-html`。既定はpanelとtext。任意で `--title`、`--size`、`--ttl-ms`、`--collapsed`、panelに `--dock right|left|top|bottom|float`、bandに `--edge top|bottom` を指定。種類の異なる指定や未知の値は拒否。本文は `--text`、`--file PATH`、パイプのいずれか。成功時に `display` と `cursor` を返す |
| `list` | 自分の面の `displays`、現在の `cursor` とサーバーの `epoch`。本文なし |
| `close [--] NAME` / `close --all` | 対象を閉じ、`closed` に実際に閉じた名前を返す |
| `send NAME [--json JSON]` | パイプのJSONも可。CLIが選んだ表示ID・版の準備済みスクリプト面へ送る。 `queued` は配信の受付件数 |
| `wait [NAME] [--after CURSOR] [--timeout-ms N]` | 操作または閉鎖を1件まで待つ。カーソル省略時は現在位置から待つ |
| `events [NAME ...] [--after CURSOR]` | 最大8名。開始、操作、閉鎖、履歴超過、終了をNDJSONで受け取る |
| `--features` | 現在の形式、スクリプト許可、上限、画面の件数を返す |

`set` は同じ名前で表示IDを保持し、内容の版を更新します。ペイン内で別の作者が使っている名前は `conflict` になります。他のペインには同じ名前を使えます。 `send` 中にその表示が更新された場合は、呼び出し時に選んだ版の変更を検知して終了します。

先頭がハイフンの名前を閉じたり待ったりするときは、オプションの後に `--` を置きます。名前が `--all` の面だけを閉じる例は `sodactl display close -- --all` です。

静的HTMLでは `data-soda-action` をボタンやフォームに付けます。次の例はクリックを1件待ちます。ボタンの `value` は操作の `data.value` から読めます。

```sh
sodactl display set confirm --format html --wait --timeout-ms 30000 \
  --text '<button data-soda-action="confirm" value="yes">続ける</button>'
```

`set --wait` は作成した版で待ちます。 `wait` の結果は `status`、`cursor`、`dropped`、`event` を持ちます。 `status` は操作・閉鎖を受け取った `event`、時間切れの `timeout`、指定版の置換を示す `changed`、履歴超過で受け取れる行が無かった `overflow` のいずれかです。イベントには `pane_id`、`id`、`version`、`name` と `at_ms` が付きます。操作には `action` と任意の `data`、閉鎖には `reason` が付きます。

同じペイン実行にいる間は最後に受け取った `cursor` を `--after` で指定して待機を再開できます。CLIの待機接続を閉じても表示は残り、ペイン実行が終わるとその面と履歴は回収されます。待機は1〜60秒、既定30秒、同時4本／ペインと全体32本です。履歴は実行ごとに最大64件・64KiBで、超過したときは古い行から落ちます。

終了コードは成功0、拒否・通信結果が分からない場合1、使い方の誤り2です。 `outcome_unknown` が返った場合は、同じペインから `list` で反映結果を調べられます。スクリプト表示は管理画面の「表示設定」で許可した場合に使えます。 [表示面の設定と上限](display.md)

## 開発Webアプリの候補を登録する

Linux版Sodashitsuで、開発アプリと同じマシンにある起動中のペインから操作します。名前とループバックのポート番号を登録し、JSONで候補のID、世代と状態を受け取れます。

```sh
sodactl preview register --name Web --port 5173
sodactl preview list
sodactl preview register --name Web --port 4173 --replace
sodactl preview stop 候補ID
sodactl preview remove 候補ID
```

同じペイン実行で同名の候補を更新するには `--replace` を指定します。IDは引き続き使え、世代は変わります。停止済みの候補も一覧に残ります。停止・削除する直前に候補が更新された場合は `preview_changed` が返るので、一覧で現状を確認できます。

停止済みを含めて1ペインの実行につき8件、サーバー全体で32件まで登録できます。ペインの実行が終わると、その実行に属する候補は回収されます。サーバー再起動後は新しいペイン実行から登録します。ログイン済みの通常WebSocketと、機器を選んだTerminalClientのWebSocketも、実行先の同じ候補を扱います。

## 開発Webアプリの表示先を許可する

HTTPSまたはローカルのループバックで開いたブラウザーで実行中のペインを選び、端末ツールの「Webプレビュー」から「このペインでの表示を許可」を押します。画面に表示先IDが出ます。同じペインで次のコマンドを実行すると、現在の実行に対する表示先だけをJSONで確認できます。

```sh
sodactl preview viewers
```

結果は `{"viewers":[{"id":"表示先UUID"}]}` です。表示先が無ければ `{"viewers":[]}` です。別のペインを指定するオプションはありません。

画面ごとに別のIDが発行され、サーバー1台につき32件まで許可できます。パネルを開いている間は30秒ごとに更新され、最後の許可または更新から90秒で期限が切れます。許可の取消、パネルを閉じる操作、接続終了、対象の実行終了で表示先が消えます。別のペインを選ぶとパネルは一時的に隠れ、元のペインを選び直すと同じ表示に戻ります。再接続した画面では、表示を再度許可します。

### ペインのCLIから表示を開く

候補を登録し、ブラウザーでそのペインの表示を許可して、ブラウザーPCのヘルパーを接続します。同じペインから次のように実行できます。

```sh
sodactl preview open
sodactl preview open 1234abcd --viewer abcd1234
```

候補と表示先は完全なUUIDか、4文字以上の一意な先頭部分で指定します。候補または表示先を省略できるのは、それぞれの一覧に1件だけある場合です。候補の一覧には停止済みの登録も含まれます。表示先のパネルが隠れている場合は、対象のペインをブラウザーで表示すると起動が進みます。

ブラウザーが同じ依頼のアプリを読み取って受理すると、標準出力に `{"request_id":"依頼UUID","status":"view_opened"}` を1行返し、終了コード0になります。CLIは候補の検索から最大30秒待ちます。拒否・接続の失敗は終了1、引数の誤りは終了2です。失敗時の標準出力は空です。起動要求を送った後に返信を確認できなかった場合は `outcome_unknown` が返ります。表示先のパネルで結果を確認できます。受理前にCLIを中断すると依頼は取り消されます。受理済みの表示は表示先で `プレビューを閉じる` を押すまで利用できます。

同じ表示先で次の依頼を受理すると、新しい表示に切り替わります。「表示するアプリ」から前の表示に戻れます。「プレビューを閉じる」は選択中の表示を閉じます。

### ブラウザーPCでヘルパーを接続する

「このペインでの表示を許可」を押すと、操舵室がヘルパーの自動起動を試みます。PCの確認を求められた場合は、ブラウザーでローカルネットワークへのアクセスを許可してください。「ヘルパー接続中」が表示されたらアプリを開けます。起動に失敗した場合は、画面から再試行できます。

手動で接続する場合は「表示を許可して手動で接続」を押します。自動起動を試した後で切り替えると、手動接続用の新しい表示先UUIDが発行されます。表示を許可したブラウザーのPCで、操舵室Aの現在のログインセッションを `SODA_SESSION` に設定し、画面の表示先UUIDを指定して実行します。別の機器Bのペインを許可した場合は、操舵室AのURLと、Aに登録したBの機器UUIDを指定します。独自の認証局を使う場合は `--ca-file` で証明書を指定できます。

```sh
sodactl preview helper --url https://soda.example --viewer 表示先UUID
sodactl preview helper --url https://soda.example --viewer 表示先UUID --machine 機器UUID
```

接続するとヘルパーID、表示先ID、ペインの現在の実行とブラウザーのOriginを、`status` が `helper_ready` のJSON一行で返します。画面の「接続を確認」を押すと接続状態をすぐに確認できます。表示許可の自動更新でも30秒ごとに反映されます。1つの表示許可には1つのヘルパーを接続できます。使用中の表示先を別プロセスで指定すると `preview_busy`、期限切れや取り消された表示先は `preview_not_found` です。

CLIは10秒ごとに更新し、最後の更新から30秒で期限が切れます。Ctrl+Cまたはプロセスへの終了シグナルで接続を閉じます。表示許可の取消、ペイン実行の終了、操舵室か選択機器の切断でも資格が失効します。別機器では、選択機器が表示元WebSocketの終了を受け取った時点か、SSH回線が閉じた時点で資格が失効します。切断後は新しい表示許可を出して改めてCLIを実行してください。

手動ヘルパーは表示の依頼を受け取ると、ブラウザーPCの `127.0.0.1` に、その依頼専用の一時ポートを開きます。表示先が取得するURLのホストはランダムな `p<32桁>.localhost` です。初回のチケットは1回だけ使え、ブラウザーは操舵室のログインとは別のHttpOnly Cookieでアプリを使います。期限は最大29分です。表示を閉じると対応する待受と上流接続を回収します。

### 操舵室の画面からアプリを開く

ヘルパーを接続したら、「Webプレビュー」の登録済みアプリから「開く」を押します。アプリを新しく登録する場合は、開発アプリが待ち受けているポートと名前を入力します。認可とアプリの読取りが終わると、パネル内にアプリが表示されます。ブラウザーの接続許可の案内が出た場合は、操舵室サイトのローカルネットワークへのアクセス権限を確認してください。

「開くのを取り消す」で準備を中止できます。表示後に「プレビューを閉じる」を押すとアプリの接続を回収し、同じ表示先で別のアプリを開けます。許可ごと終了するには「許可を取り消す」か「閉じる」を押します。

### WebSocketで表示を準備する

現在の候補、表示先とヘルパーが揃うと、操作を始めた認証済みWebSocketから `preview_prepare` を呼び出せます。ペイン実行の `workspace_id`、`pane_id`、`run_id` と候補の `id`、`expected_generation` を指定すると `request_id` が返ります。表示先が複数あるときは `viewer_id` が必要です。対象の表示先にヘルパーがいないときは `preview_gateway_unavailable` が返ります。

割り当てられたヘルパーの同じWebSocketで `preview_helper_work` に `viewer_id` と `helper_id` を送ると、未取得の依頼を一件ずつ受け取れます。取得できる依頼が無ければ `{"job":null}` です。依頼は1台につき16件まで保持します。表示元が受理する前は確定から25秒が上限です。取得済みの依頼と受理済みの表示も同じ枠を消費します。受理前の依頼を取り消すには、元のWebSocketから `preview_cancel_prepare` に `request_id` を送ります。

同じヘルパーのWebSocketで `preview_helper_active` に `viewer_id` と `helper_id` を送ると、起動情報が有効な依頼IDを `{"active":[...]}` で取得できます。手動ヘルパーはこれを使って終了した待受を閉じます。

準備の結果は依頼IDです。実アプリを転送する前に、担当ヘルパーは同じWebSocketから `preview_helper_ready` で起動情報を登録できます。表示許可を作ったWebSocketは `preview_offer_list` で候補と状態を確認し、`preview_offer_get` で一件の起動情報を取得できます。起動URLのフラグメントにはチケットが含まれます。

表示元が `preview_view_accept` で受理すると、元の依頼WSから `preview_view_status` で `view_opened` を確認できます。受理後は元の依頼WSを閉じても、起動情報の有効期限までは、表示先・ヘルパー・ペイン実行と候補が有効な間、同じ表示を保持します。表示元は `preview_view_close` で終了できます。

担当ヘルパーは同じ制御WebSocketから、現行の依頼のアプリへHTTPを転送できます。`preview_http_begin` で開始し、`preview_http_write`・`preview_http_read` で送受信し、`preview_http_cancel` で終了します。送信先は登録ポートのループバックです。アプリWebSocketも `preview_ws_begin`、`preview_ws_write`、`preview_ws_read`、`preview_ws_cancel` で転送でき、上流が選んだサブプロトコルとテキスト・バイナリーを保持します。

## 会話の作業先とメモ

Linuxの通常ログインから、会話が動く側の完全UUIDとrunを明示します。以下はBashの例です。

```bash
scope=(--url "$SODA_URL" --workspace "$WORKSPACE_ID" --pane "$PANE_ID" --run "$RUN_ID")
sodactl workspace binding status "${scope[@]}"
sodactl workspace binding prepare set --target-workspace "$TARGET_WORKSPACE_ID" --expect-revision none "${scope[@]}"
# 元・先・パスを確認し、返答の result.context_id を CONTEXT_ID に指定する
sodactl workspace binding set --confirm "$CONTEXT_ID" --target-workspace "$TARGET_WORKSPACE_ID" --expect-revision none "${scope[@]}"
sodactl workspace memory context --binding-revision "$REVISION" "${scope[@]}"
sodactl workspace memory list --context "$CONTEXT_ID" --binding-revision "$REVISION" "${scope[@]}"
sodactl workspace memory read MEMORY.md --context "$CONTEXT_ID" --binding-revision "$REVISION" "${scope[@]}"
sodactl workspace memory write MEMORY.md --context "$CONTEXT_ID" --binding-revision "$REVISION" --expect-version new "${scope[@]}" < note.txt
```

`REVISION` は有効な固定の版、メモの `CONTEXT_ID` はmemory contextの返答です。既存メモの更新では `new` の代わりにreadの `content_version` を渡します。固定先変更は現在の版をprepare/setの両方へ渡します。解除は `binding prepare clear --expect-revision REV`、返ったIDで `binding clear --confirm ID --expect-revision REV` です。必要なら共通オプションに `--ca-file` を付けてください。

成功は標準出力 `{phase,result}`、失敗は標準エラー `{phase,code,known}` のJSON1行。終了コードは0、入力不正2、認証拒否3、その他1です。送出後の応答断・401では `phase:unknown` になる場合があり、終了コードだけで未実行とは判断できません。現在の固定確認、新しいcontext、同名読取りの順で観測し、自動再送しないでください。同じ本文があっても、その送出の成功を証明したことにはしません。[固定と確認ID](work-binding.md)・[メモの上限と保存](work-memory.md)

## セッションのメモと ToDo

```sh
sodactl agent notes
sodactl agent todos
sodactl agent notes PANE --url https://127.0.0.1:7780 --ca-file /absolute/path/to/ca.pem
sodactl agent todos PANE --url https://127.0.0.1:7780 --ca-file /absolute/path/to/ca.pem
```

ペイン内で対象を省略すると、そのペインと実行に限定した読み取り口を使います。管理ログインは不要です。対象を明示する場合は同じサーバーへの通常ログインが必要で、ペインの UUID または一意な 4 文字以上の先頭部分を指定します。両経路は互いにフォールバックしません。CLI は読み取り専用です。

成功時は `source` と `notes`、または `source`、`state`、`partial`、`items` を持つ JSON を標準出力へ 1 行で出します。ToDo の空、部分、取得不可も正常な応答なら終了コード 0 です。失敗時は標準出力を空にし、理由を標準エラーへ出します。認証・自ペイン権限の拒否は 3、引数不正は 2、対象変更・通信などその他の失敗は 1 です。[対象と操作](session-tools.md)

## Windows x86_64 MSVC 配布 CLI（`sodactl.exe`）

Windows 11 x86_64 向けには `scripts/package-windows-cli.py` で配布アーカイブ `sodashitsu-windows-x86_64-cli-<commit12>.zip`（`bin/sodactl.exe`・`INSTALL.md`・全ファイル SHA-256 記載の `manifest.json`）を生成・展開して利用できます。

- **起動・認証・状態取得・終了**:
  - `sodactl.exe --help`（終了コード `0`）
  - `SODA_TOKEN` を設定して `sodactl.exe login --url http://127.0.0.1:<port>` を実行し、1 行 43 文字のセッショントークンを取得（終了コード `0`）
  - `SODA_SESSION` を設定して `sodactl.exe session --url <url>`（`{"authenticated":true}`）・`sodactl.exe state --url <url>`（単一行 JSON `snapshot`）・`sodactl.exe logout --url <url>`（`{"authenticated":false}`、終了コード `0`）を実行。ログアウト後に同じ `SODA_SESSION` で `session` を呼ぶと失効済みとして終了コード `3` で拒否されます。
- **終了コード契約**: 成功 `0`、引数不正・`SODA_SESSION` 未設定・非ループバック HTTP URL 拒否は `2`（標準出力空・標準エラー単一行 JSON）、不正 43 文字セッションやログアウト後失効などの認証拒否は `3`（標準出力空・標準エラー単一行 JSON）です。
- **除外境界**: Windows ネイティブのサーバー・TUI・メディア/質問/通知・管理操作全体・製品全体配布は別段階（`T9.02.windows`〜`T9.04.windows`・`T11.01.windows`〜`T11.03.windows`）、macOS は別段階（`T9.01.macos`）で扱います。
