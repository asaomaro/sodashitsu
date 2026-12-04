# PJのファイル（Rust版）

ブラウザ上部の「ファイル」、Linux の通常 TUI の `Ctrl+B w`、または通常認証の `sodactl workspace file` から、ワークスペースに明示設定したプロジェクトフォルダの一覧・名前検索・文字列検索・読込・保存を利用できます。認証付き HTTP API からも同じ機能を使えます。新規利用向けの現行APIで、Node版の設定や保存形式の引継ぎは行いません。

Linux上のサーバが読めるPJが対象です。現在の作業ディレクトリをPJと推測しません。このファイル画面での Git 操作、ファイルの作成・名前変更・削除、バイナリエディタ、SSH 先や別マシンのファイル操作は未対応です。Git の読取りは通常 TUI の `Ctrl+B G` または `sodactl workspace git` を使います。

## 画面で使う

最初に「アプリ/ビュー」でプロジェクトフォルダを設定します。「ファイル」を開くと現在のワークスペースの直下を表示します。フォルダのボタンと「上のフォルダ」「プロジェクト直下」で移動し、名前や本文を検索します。本文の検索結果を選ぶと対象の行を表示します。内容はHTMLとして実行しません。

本文は通常のテキスト欄で編集し、「保存」またはCtrl/Cmd+Sで一度送信します。IME変換中は保存・退出しません。文書の切替・再読込・一覧の更新・閉鎖で未保存の入力を失う場合は、先に確認します。「編集を続ける」が初期選択です。ページの再読込・閉鎖にもブラウザの確認を出します。入力は自動で永続化しません。

保存結果は「結果を確認」で手動更新します。保存ID・state・effect・後片付けの状態を分けて表示し、結果不明でも再送しません。閉じても既知の保存結果は保持します。「結果の追跡を終了」は別の確認があり、サーバの保存を取り消す操作ではありません。次の保存には明示的な再読込が必要です。

保存後は新しく読込して次の文書IDを得ます。保存後に外部更新が見つかった場合は入力を保持し、「入力を保持して編集を続ける」か「外部更新を採用」を選びます。競合・接続断・PJ変更でもdraftを別PJへ自動保存しません。再接続・PJの往復・非表示化の後は、古い文書を保存せず明示的に読み直します。

### 端末版と CLI

端末版では `Ctrl+B w` から PJ の設定、一覧、検索、閲覧、編集、`Ctrl+S` による保存、`Ctrl+R` による記録の確認を行えます。未保存の破棄や PJ の変更は確認が必要です。接続・PJ・元の実行の変化で古い文書を新しい対象へ保存しません。[端末版の操作](tui.md#pj-のファイルを編集する)

CLI は通常ログインの `SODA_SESSION` と完全な workspace ID から scope を取得します。`workspace file read` の結果にある文書 ID で `save` または `status` を指定し、保存本文は標準入力から渡します。`workspace file save` は保存先を workspace や path で上書きできません。保存結果を確認できなければ、エラーに含まれる既知の文書 ID で同じセッションから status を確認します。[CLI の構文と終了コード](sodactl.md#通常セッションでワークスペースと-pj-を使う)

## 読む・探す

一覧と検索はPJからの相対パスを指定します。絶対パス・親への移動・相対パス中のシンボリックリンク・Git管理領域は扱いません。明示設定したPJ自体がシンボリックリンクである場合は、検証した実体を固定して扱います。

ファイルはUTF-8、NULを含まない512 KiB以下の通常ファイルに限ります。ハードリンクされたファイルは扱いません。一覧・検索には件数・走査量・時間の上限があり、`limited: true` は全件を調べ終えていないことを示します。検索は正規表現ではなく文字列一致で、大小無視はUnicodeの小文字化による比較です。

## 保存と結果の確認

保存には先に読込で発行された文書IDが必要です。同じ文書IDで受理する保存は一度だけです。再送しても別の文面で書き直しません。保存後の次の編集には、新しく読み込んだ文書IDを使います。期限切れ・通常再起動で消失したIDから保存を再作成しません。

書込み可能と判定されたファイルだけを受理します。読込時の内容・実体・メタデータが変わっていれば競合として拒否します。元の通常のパーミッションを維持し、一時ファイルを使って置換します。ACLや拡張属性の保持、電源断に対する完全な永続性は保証しません。最終検査と置換の間に別のプログラムが変更する競合を、完全に排除する仕組みではありません。同じOSユーザーからの操作を隔離するサンドボックスでもありません。

| state | 意味 |
|---|---|
| idle | 読込済み。まだ保存を受理していない |
| queued / writing | 保存を受理し、待機中または処理中 |
| committed | 現在の権限確認を通過。置換の成功はまだ未確定 |
| saved | 実際の置換と後片付けを確認済み |
| failed | 固定の理由で失敗。`effect` と `cleanup_incomplete` も確認する |
| cancelled | 置換前に取り消された |
| unknown | 結果が不確定。自動再送しない |

`effect: replaced` と `cleanup_incomplete: true` の組合せでは、ファイルは置換され、後片付けに失敗しています。通信が切れた場合は既知の文書IDでstatusを確認します。PJを変更・解除しても、元の認証セッションから既知の結果を確認できます。別のログインセッションには結果を公開しません。

## HTTP API

既存のログインで得たsession cookieを使います。Host/Origin/TLSの規則は他の現行APIと共通です。WebSocketの画面grantは要求しません。全てPOST、`Content-Type: application/json`。UUIDは完全なIDを指定します。

| path（`/api/v1/files/`以下） | 本文 | 結果 |
|---|---|---|
| scope | `{workspace_id}` | `{scope_id,workspace_id,project_dir,expires_at}` |
| list | `{scope_id,path}` | `{path,entries:[{name,kind}],limited,skipped}` |
| read | `{scope_id,path}` | `{document_id,path,text,version,writable,expires_at}` |
| search | `{scope_id,path,query,mode,case_sensitive}` | `{matches:[{path,line,snippet}],limited,skipped}` |
| save | `{document_id,text}` | WriteStatus |
| status | `{document_id}` | WriteStatus |

WriteStatusは`{document_id,path,state,effect,cleanup_incomplete,error,version}`。未指定の値は省略せず`null`です。searchのmodeは`name`か`text`、名前検索のline/snippetはnull、本文検索の行番号は1から始まります。versionはSHA256です。scopeと文書の期限は15分で、参照や再送では延長しません。受理済みで処理中の保存は、期限だけで追跡を失いません。

同時IOは2、保存は1、待機要求は8までです。scopeは全64/セッション8、文書は全128/セッション32までです。上限に達した場合は429。本文上限は通常16 KiB、saveだけ3 MiB+16 KiBで、展開したtextには別途512 KiBの上限があります。認証は本文収集前にも確認します。本文超過の413は共通の`input_limit`、未認証401は`authentication_required`、Host/Origin拒否403は`origin_or_host_rejected`です。

ファイル操作の失敗は`file_invalid`、`file_not_found`、`file_unsupported`、`file_changed`、`file_stale`、`file_busy`、`file_cancelled`、`file_io`、`file_internal`、`file_timeout`、`file_result_unknown`の固定codeで返します。OS内部のエラー文やファイル内容を診断に含めません。受理後の保存失敗はHTTPエラーに置き換えず、文書IDのWriteStatusに記録します。読込・検索は受付から5秒、保存の期限は確定前の10秒です。確定したIOは応答待ちや停止待ちが取り消されても実際の完了まで追跡します。
