# 規約・スキルの参照（Rust版）

ブラウザ上部の「規約・スキル」、Linux のローカル通常端末、または通常ログインの `sodactl` から、現在のワークスペースに設定したプロジェクトの規約と、Claude / Codex 向けスキルの候補を確認できます。先にプロジェクトフォルダを設定してください。端末の作業ディレクトリからは推測しません。

表示するものは参照候補です。実際のエージェントで有効か、実行を許可されているかは判定しません。スクリプト、規約のインポート、コマンドは実行せず、スキルの導入や編集も行いません。現在はLinux上のサーバが読める資料を対象とします。

## 画面で使う

1. 「規約・スキル」を開き、エージェント種別を選びます。開いた時と種別変更時に一覧を取得します。
2. 出所と相対パスを確認し、規約またはスキルのボタンを選びます。本文は読取専用のテキスト欄です。候補の絞り込みは取得済みの一覧内だけで行います。
3. スキル配下の資料は「スキル内の相対資料パス」に、例えば `references/example.md` と入力して「資料を読む」を選びます。規約にはこの操作はありません。SKILL.md本体は候補のボタンから読みます。
4. 「一覧に戻る」で別の候補を選び、「閉じる」またはEscapeで戻ります。Tab/Shift+TabとEnterでも操作でき、本文は通常のコピー操作で取得できます。IME変換中のEscapeでは閉じません。

HTMLやMarkdownも原文テキストとして表示し、コードやリンク先を評価しません。APIの本文とSHA-256は原文のUTF-8バイトに対応します。テキスト欄とコピーの改行表現はブラウザ・OSに従います。

PJ変更・解除・往復、接続断、ログアウト、確認結果の期限切れでは古い本文を採用しません。再接続しても自動で読み直さず、「一覧を更新」して選び直します。資料が外部で変更された場合も同様です。別ワークスペースの更新だけで現在の候補や本文は捨てません。開閉以外の遅い応答で入力中のフォーカスを動かさず、この画面のキー・貼り付け・ホイールを端末へ送信しません。

「一覧には取得できなかった候補があります」と出た場合は、上限、読取不可、対象外の形式、不正メタデータ、無効な参照元の件数を確認してください。不完全な一覧を全候補と見なさず、必要なら設定やファイルを直して明示的に更新します。同じ物理スキルが重複している場合は件数とともに一つへまとめます。同名で実体が異なる候補は残します。

## 端末版で使う

Linux で `soda` または `soda --state-dir ABS` を通常起動し、参照したいワークスペースを表示します。`Ctrl+B` に続けて小文字の `i` を押すと「Work inspection」が開き、現在のワークスペースと設定済みプロジェクトを確認できます。パスが長く表示しきれない場合は端末を広げてください。プロジェクトが未設定の場合は先に設定します。通常のキー入力と、端末から届く対応した CSI-u 形式のキー入力で操作できます。

1. 上下キーで Codex または Claude Code を選び、Enter で一覧を取得します。
2. 一覧は規約とスキルを ID・出所・相対パス・名前・説明・各種の印とともに表示します。長い一覧は左右キーでも移動できます。本文の SHA-256 は本文画面の表示で確認できます。上下キー、PageUp / PageDown、Home / End で候補を選び、Enter で本文を読みます。`/` で一覧を絞り込み、Enter で適用します。空の絞り込みを適用すると解除できます。
3. スキルを選んで `p` を押すと資料の相対パスを入力できます。例えば `references/example.md` を入力して Enter を押します。本文では上下・左右、PageUp / PageDown、Home / End で移動します。Esc で一覧へ戻ります。
4. `t` で種類の選択へ、`Ctrl+R` で現在の対象を確認して一覧を明示的に更新します。Esc で元の端末へ戻ります。取得中も Esc、`t`、`Ctrl+R` で操作を取り消し、選び直したり更新したりできます。

一覧の `partial=true` は取得できなかった候補があることを示します。診断の種類・件数、重複数、名前や説明を補った印、標準外の名前の印を確認してください。必要な資料が見つからない場合は設定やファイルを確認して更新します。同名でも実体が異なる候補は出所を見て選べます。

一覧は最大15分で期限が切れ、本文の読取りでは延長されません。プロジェクト・接続・端末の実行が変わった場合、期限が切れた場合、またはファイルが変わった場合は画面の案内に従って対象を確認し、明示的に更新して選び直してください。問い合わせ中に別の画面操作などで状態が更新された場合も、安全のため結果を採用せず更新を求めることがあります。待機中にファイルや一覧を監視し続ける機能ではありません。

この画面はローカルの通常起動で利用できます。SSH 接続先や `soda tui --tab` / `--pane` の固定表示では使えません。候補は読取り専用であり、エージェントによる利用や実行を許可するものではありません。

## 通常 CLI で使う

通常ログインのセッションを `SODA_SESSION` に設定し、サーバーの URL を `--url` で指定します。HTTPS に専用 CA を使う場合は `--ca-file` に絶対パスを指定できます。各 ID は省略しない完全な UUID です。

```sh
sodactl workspace project get --workspace "$WORKSPACE_ID" --url "$SODA_URL"
sodactl workspace reference list --workspace "$WORKSPACE_ID" --kind codex --url "$SODA_URL"
sodactl workspace reference read --catalogue-id "$CATALOGUE_ID" --item-id "$ITEM_ID" --url "$SODA_URL"
sodactl workspace reference read --catalogue-id "$CATALOGUE_ID" --item-id "$ITEM_ID" --path references/example.md --url "$SODA_URL"
```

まず `project get` で設定済みプロジェクトを確認し、`list` の `result.catalogue_id` と選んだ項目の `id` を `read` に渡します。`--kind` は `codex` または `claude`。`--path` の省略は規約またはスキルの本体、指定はそのスキル内の相対資料です。各コマンドは同じ URL と通常セッションで実行します。プロジェクト確認と一覧取得は別の時点の観測です。その間の変更もあり得るため、失効や変更のエラーが出た場合は設定を確認して一覧から選び直してください。

成功時は標準出力に `{"phase":"observed","result":{...}}` の JSON を1行出します。`result` は検証済みの一覧または読取り結果です。JSON 文字列をデコードすると原文の UTF-8 を得られ、`version` の SHA-256 と照合できます。失敗時は成功結果を標準出力へ出さず、標準エラーに `phase`、有限の `code`、確認できた ID を含む `known` を JSON 1行で出します。`phase` は送信前の `not_sent`、拒否された `rejected`、結果を確認できなかった `unobserved` です。

終了コードは成功 0、引数・ローカル入力の誤り 2、認証・通常アクセスの拒否 3、その他の失敗 1 です。完了前の Ctrl+C は通常の OS 中断として扱い、上記の失敗 JSON を返すとは限りません。シェルでは通常 130 になります。

## 参照する場所

| 種別 | 規約の候補 | スキルの候補 |
|---|---|---|
| Codex | エージェント設定先と各PJの `AGENTS.override.md` / `AGENTS.md`。同じ場所では非空のoverrideを優先 | 各PJの `.agents/skills`、HOMEの `.agents/skills`、Codex設定先の `skills`、固定の `/etc/codex/skills` |
| Claude | 設定先の `CLAUDE.md`、各PJの `CLAUDE.md` / `.claude/CLAUDE.md` / `CLAUDE.local.md` | 各PJの `.claude/skills`、Claude設定先の `skills` |

Codex設定先は起動時の `CODEX_HOME`、未指定時はHOMEの `.codex`。Claude設定先は起動時の `CLAUDE_CONFIG_DIR`、未指定時はHOMEの `.claude`です。環境は要求ごとに読み直しません。任意の探索ルートを画面やHTTPから追加する機能はありません。

PJの祖先は最寄りの `.git` エントリまで最大16階層で、見つからない場合は現在のPJだけです。スキル内の探索は最大4階層・2000項目。設定したルート自体のsymlinkは実体を固定して扱い、配下のsymlink、特殊ファイル、複数hardlink、逸脱するパスは参照しません。相対資料には絶対パス、空、`.`、`..`、逆斜線や管理用の名前を使えません。バイナリや不正UTF-8、NULを含む本文も対象外です。

SKILL.mdは128 KiB、先頭のYAMLは16 KiBまで。名前は64、説明は1024 Unicode文字までです。Codexは名前・説明とも非空文字列が必要です。Claudeは未指定の名前をフォルダ名、未指定の説明を本文の最初の非空行から補い、その印を表示します。明示的なnull、数値、不正YAMLなどは修復しません。標準の命名形式から外れる名前には注記しますが、実行可否の判定には使いません。

## HTTP API

既存のログインで得たsession cookieを使います。読取APIにWebSocketの画面grantは不要で、IDだけでは権限になりません。Host/Origin/TLSの規則は他の現行APIと共通です。全てPOST、`Content-Type: application/json`。重複キー、未知キー、欠けたnull欄や旧形式は拒否します。

| path | 本文 | 結果 |
|---|---|---|
| `/api/v1/work/inspect` | `{workspace_id,kind}`。kindは `claude` または `codex` | `{catalogue_id,workspace_id,kind,expires_at,partial,diagnostics,duplicates,skills,rules}` |
| `/api/v1/work/read` | `{catalogue_id,item_id,path}`。本体ならpathはnull、スキル配下の資料なら相対パス | `{catalogue_id,item_id,path,version,text}` |

UUIDは実際のワークスペース・確認結果・候補の完全なIDを指定します。候補のsourceは `{role,ancestor}` で、roleは `project` / `user` / `engine` / `admin`。projectだけancestorが0〜16、他はnullです。skillsは名前・説明・出所・相対パス・版と補完/命名の印、rulesは出所・相対パス・版を持ちます。絶対ホストパスや本文は一覧へ含めません。版はSHA-256、expires_atはUTCミリ秒です。partial時のdiagnosticsは固定codeと件数だけです。

確認結果の期限は受付から最大15分で、読むだけでは延長しません。再取得が成功すると、同じセッション・PJ・種別の古い確認結果を置き換えます。保持上限のための退避も同じセッションの古いものだけで、他セッションを追い出しません。退避・期限切れ・通常再起動後の古いIDは404となり、黙って再作成しません。別セッションのIDでも読めません。

入力は16 KiB、返答は3 MiB+16 KiBまで。本文は512 KiB、候補数はスキル256・規約64、確認結果は全体16・セッション4です。保持するmetadataと読取検証情報のlogical byte上限は全体512 KiBで、本文やFDを長期キャッシュしません。この値はプロセス全体のメモリ使用量ではありません。同時IOは1、待機は4、要求の観測期限は5秒。取消・接続断・期限返答後も受理済みIOの実際の終結まで所有し、終了処理と状態領域の排他を保ちます。

エラー本文は `{error:{code}}` だけです。

| HTTP | code |
|---|---|
| 400 | `work_invalid` |
| 401 / 403 | `authentication_required` / `origin_or_host_rejected` |
| 404 / 405 | `work_not_found` / `method_not_allowed`（Allow: POST） |
| 409 | `work_stale` / `work_changed` / `work_unsupported` |
| 413 / 429 | `input_limit` / `work_busy` |
| 503 | `work_cancelled` / `work_io` / `work_internal` / 共通の `unavailable` |
| 504 | `work_timeout` / 共通の `deadline` |

OSのエラー文、本文、tokenを診断へ含めません。状態や認証の変更と、ファイル実体・内容の変更はそれぞれ検査します。ファイルシステム全体の原子的なsnapshotは約束しません。

## 検証と対象外

恒久確認は `./scripts/smoke --work-inspection`。Core・実認証・有限runtime・HTTP・私有process・Vue unit・実served browserを実行します。ブラウザ検証にはNode 24以上とPlaywrightが必要です。試験のHOME/PATH/cwd/config/PJ/state/portは私有で、system Codex skillsが実在する環境ではprocess/browser fixtureが走査前に失敗します。HTTP単独では私有adminルートを使います。

エージェントの起動・操作、machine / SSH 先の参照、規約やスキルの実行・導入・編集、メモや会話の引継ぎ、デスクトップの参照画面はこの機能に含みません。対象は Linux 上のサーバーが読める資料です。
