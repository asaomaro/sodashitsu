# 仕様: 端末のファイルを開き、取得し、元の場所を使う

## 概要

端末の出力から選んだファイルを対象マシンで確かめ、利用者が明示的に操作したときに開くかダウンロードする。同一マシンのドロップでは、AC4の条件で元パスを確認し、既存の入力順を守って貼り付ける。Linuxの通常認証済みWebと選択中のSSH端末を、配布Vueで一連の操作として受け入れる。

## 設計方針

- 小さいJSONの候補確認・操作準備・結果確認は既存のHTTPとSSHの通常中継に載せる。ファイル本文には専用のGETとSSHチャネルを使い、既存のJSON制限を維持する。ブラウザー標準のダウンロードへストリームを渡す。全量のJavaScript fetch・Blobや、汎用の中継制限の引き上げは不要。（調査F5、F12〜F16、F19、A5〜A7）
- 操作を準備したマシンが一回限りの短命UUIDを発行する。選択したSSH先Bが発行したUUIDは接続元Aで台帳を複製せず、Aのscopeと物理接続IDを明示した限定GETでBへ渡す。ブラウザーGETにカスタムヘッダーを求める案は採らない。UUIDだけではアクセスできず、各段で既存の認証と所有を確認する。（F9、F15、F17、A4、A7）
- パスの候補検出は検証済みnativeセルから行う。現在の対象のcwdとOS権限で解決し、開く・取得する直前に対象を再確認する。raw VTの再解釈、表示時cwdの記録、PJ設定を必須とする方式は追加しない。（F1、F6〜F9）
- ファイルの実体確認と有界読み取りは既存の所有付きIOとFD検証を使う。通常ファイルの権限は通常認証・現在の端末とOSユーザーに結び付ける。拡張成果物の承認、ScriptHtml、private UIDポリシー、PJのパス型をこの入口の条件に転用しない。（F11〜F13、A5〜A6、決定D2）
- 元パスとコピーの判断は要件AC4を唯一の入力とする。要件スコープはAC4への参照へ一元化済み（決定D3、D4）。元パスの照合とコピーを同じ入力ジョブの中に置き、既存の受理順と保持時間内で一つを実行する。（F3、F17、A3）

## 対象範囲

- `crates/protocol` の限定DTO、`crates/server/src/runtime/{http,panes,transport}` の認証・対象確認とLinuxファイル操作。パス検査と保持FDを `crates/artifacts/src/{file,io}.rs` の既存部品へ小さく追加する。
- `crates/server/src/runtime/{http/machines,machines,bridge}` と `crates/machines/src/control.rs` の専用ファイル取得チャネル。既存設定・プロトコルの他機能は同じ動作を保つ。
- `web/src/{terminal,client,dropped-file,machine-scope}.ts`、`web/src/components/{TerminalPane,PaneView,WorkspaceSession,AgentTerminalWindow}.vue` の候補表示、操作、同一マシン設定、入力。既存の配布物と利用手順・関連検証を同じworkに含める。

## 依拠する既存の事実

| 調査の根拠 | 確かめた場所と設計への入力 |
|---|---|
| F1、F6、A1 | `web/src/protocol.ts::cells/Row` にnativeセル幅、列、折り返し、hyperlinkがある。`NativeDisplay` は行キーを扱い、`safeLink` と `TerminalPane.vue::linkHandler` はHTTP(S)を扱う。 |
| F4、F5 | 固定TSの `packages/server/src/file/FileOpener.ts` と `packages/web/src/term/FileTransfer.ts::openNow` はopener利用不可の場合だけ通常ファイルの取得へ移る。`packages/server/src/file/FileAccess.ts::read` はサイズとoffsetを確認して分割読取りを行い、`FileTransfer.ts::download` は最後に全体をBlobに保つ。調査に記録された挙動を起点に、Rustの受付とストリームを設計する。 |
| F7〜F9、A4 | `crates/terminal/src/metadata.rs::CwdHint` は表示ヒント。`crates/pty/src/linux/observation.rs::working_directory` は所有PTYのforegroundを確認する。`panes/{owner,work_binding}.rs` の `BindingRun/BindingScope::publish_run` と `dropped_files/ingress.rs::admit_remote` は現行runと認証・物理所有を囲む。 |
| F2、F10、A2、A9 | `runtime/transport.rs::accepted/connection` がTLS前のTCPアドレスを捕捉する。`http/preview_origin.rs::AcceptedPeer` はその既存格納点。プレビューの `qualifies` は別用途。`WorkspaceSession.vue` にブラウザー別設定の格納と別タブ同期がある。 |
| F11〜F13、F16、A5、A6 | `persist/src/file.rs::BoundedFile` は操作寿命内のFD。`artifacts/src/{file,io}.rs::SelectedFile/IoOwner` は保持FDと完了まで所有される読取り。`runtime/artifacts/body.rs::Head/Lease` は有界なHTTP bodyの例で、同じBrokerは拡張の認可を持つ。`runtime/transport.rs::HttpDeadline` は受理済みuploadの接続寿命を延ばす。 |
| F14、F15、A7 | `machines/proxy.rs::request_once` と `web/src/client.ts::http` は有界の全量読取り。 `http/machines/relay.rs::admit/admit_websocket` は通常cookieと物理IDを確認する。`bridge/dispatch.rs::admit/path_allowed` はB側のactorと経路を絞る。`crates/machines/src/limits.rs` のmuxデータ枠は16 KiB、信用枠は64 KiB。 |
| F3、F17、A3、A9 | `web/src/client.ts::inputDroppedFile/prepareFile` が既存のFIFOと20秒の保持を使う。`web/src/dropped-file.ts` の保存先検証は私有保存パス用。`TerminalPane.vue` にフォーカスとおのおのの端末操作の世代がある。 |
| F18〜F22 | rootの調査にあるfile URI、HTTP attachment、ダウンロードリンク、モーダル操作、Linuxの `xdg-open` の契約を使う。加えてrootの隔離HTTP/Chromium 153の確認では、gestureから約6秒後の同一オリジンのanchorで、Cookie付きGET、UTF-8のファイル名、16 MiBのnative保存、SHA一致、元画面の継続を確認した（`.git/aidev-notification-fixtures/file-download-browser-probe.log`）。これはブラウザーAPI確認であり、製品ストリームと所有の受入はAC5で行う。 |

## インターフェース / データ構造

以下は追加する契約。既存のAPIと区別する。

- JSONの基点は `POST /api/v1/terminal-files/{info,resolve,prepare,open,status,cancel}`。一意な現行WSの `Soda-Connection-Id` と、対象を取る操作では `workspace_id/pane_id/run_id` を必須にする。SSHの `resolve/prepare/status/cancel` だけを同じ固定経路の通常中継に追加し、Aの `Soda-Machine-Connection-Id` を維持する。Bは中継自身の端末actorに対応するWSのgrantを検証する。計4経路だけをA・B双方のallowlistに登録し、JSONの成功shapeと既知の固定エラーを両端で検証する。候補確認・状態照会はreadonlyとし、準備・取消は現在のIDの範囲でのみ状態を変える。未確認の失敗を既知の成功や別の操作に読み替えない。 `info` と `open` は直接の通常認証で受け付け、SSH側のallowlistと各handlerの両方でbridge actorを拒否する。Bの `prepare` は `purpose: "download"` だけを受け付ける。端末の用途が通常かエージェント専用窓かで権限を増減しない。
- ブラウザー設定はSodashitsuのオリジン単位の `auto | local | remote`。既定は `auto`。現在の設定保存と別タブ反映の構造に載せる。 `info` は自動判定と機能の有無だけを返し、IPやホストの生値を返さない。
- 以下のJSONは全て有界HTTP POST。16 KiBの既存WS入力へ載せない。 `target` は `{workspace_id, pane_id, run_id}`。 `candidate` は `{kind: "path" | "file_uri", value: string}`。パスと検査値は取得のための権限として使わない。成功値は次表のshape、失敗は `{error: {code}}`。未知フィールド・重複・不正なUUIDを拒否する。

| 経路 | JSON要求 | 成功応答 |
|---|---|---|
| `info` | `{}` | 200 `{auto: "local" \| "remote" \| "unknown", opener: boolean, download: boolean}` |
| `resolve` | `{target, candidates: candidate[], files: null \| {name, size}[]}` | 200 `{results: result[]}`。要求と同じ順に、各要素は `{kind: "file", path, revision, size}`、`{kind: "directory", path, revision}`、または `{kind: "unavailable", code}`。 `path` は引用前の論理絶対パス、`revision` は実体検査値のダイジェスト。 `files` を指定するのは元パス照合だけ。URI順と照合し不一致を返す。 |
| `prepare` | `{target, candidate, path, revision, purpose: "open" \| "download", locality: "auto" \| "local" \| "remote"}` | 201 `{action_id, kind: "file" \| "directory", expires_in_ms}`。同じ候補の現在の解決結果と `path/revision` が合う場合にだけIDを発行する。 |
| `open` | `{target, action_id, locality: "auto" \| "local" \| "remote"}` | 202 `{action_id, state, code}`。`purpose: "open"` の `prepared` IDを必須とする。記録の設定と現在の要求が一致し、「同一マシンと起動」の規則でローカルの場合だけ受け付ける。 |
| `status` / `cancel` | `{target, action_id}` | 200 `{action_id, state, code, transport}`。 `state/code` は対象側の状態、`transport` は下記のA自身の輸送観測。直接接続とB側の応答は `transport: null`。取消は現在の所有者・対象・IDが一致した操作だけを更新する。 |

- `size/expires_in_ms` は非負整数。 `revision` は正規化パス、ファイルの種別、device/inode/サイズ/mtime/ctimeを境界付きで符号化したSHA-256の16進表現。結果の `code` は該当なしならnull、エラー時は定形の識別子。404 `not_found`、409 `changed`、410 `expired`、413 `size_limit`、422 `unsupported_kind/open_refused/drop_mismatch`、429 `busy`、503 `unavailable` と `open_unavailable`、504 `timeout` を区別する。通常認証の拒否と不正型は現行HTTPの401/403/400を使う。受付後の観測には状態遷移表に従い `open_failed`、`io_failed`、`changed`、`timeout` を使う。これらは照会結果の `code` であり、受付後の応答を受付前のHTTPエラーに変えない。ファイル名・パスの内容をコードへ埋め込まない。 `open_unavailable` はローカルのopen用prepareまたはopen handlerが、openerやデスクトップセッションを利用できず、その操作でspawnを一度も試していないと確認した場合だけ返す。
- 直接のGETは `/api/v1/terminal-files/download/{action_id}`。SSHは `/api/v1/machine-channels/{scope}/terminal-file-download/{physical_connection}/{action_id}`。両方GETのみ、本文・query・Rangeなし。正規形UUIDを取り、GETの暗黙HEADは明示拒否する。AはURLのscopeと物理接続を通常cookieでpinし、専用 `terminal-file-download` チャネルのBの固定GETだけへ渡す。Bはそのactorの端末セッションとアクション記録が指す同じWS grantを照合する。直接接続と専用チャネルだけが固定GETを実行し、`purpose: "download"` の `prepared` IDだけを消費する。既存の一般HTTP中継のallowlistにはGETを足さない。WebのダウンロードURLは、現在のbindingが持つscope・物理IDだけを使う専用の生成関数を通す。既存のカスタムヘッダー付きfetchアダプターを通さない。CookieをAからBへ転送しない。AのURLのscope・物理IDやアクションIDをraw pathや任意の送り先へ解釈しない。
- 操作の受付と状態の台帳は対象側だけに置く。ランダムUUID、所有するセッションのverifier、WSのgrant、`BindingScope` とSSH時の `WeakActor`、workspace/pane/run、用途と `locality` の要求値、候補と解決時の検査値、単調時刻の期限、停止信号と状態を持つ。受理前の記録にFDを保持しない。状態と消費点は下の状態遷移表に従い、受付済みIDを再消費しない。ファイル本文も認証秘密の文字列表現も載せない。管理ログやURL参照元にID・パスを出さない。
- 追加するSSH capabilityは `terminal-file-download-v1`、`ChannelKind::TerminalFileDownload` のwire名は `terminal-file-download`。未対応の接続先にはこの操作が利用不可と示し、一般HTTPによる大容量読み取りや別マシンへの再送へ切り替えない。

| 制限 | 設計値と根拠 |
|---|---|
| 候補とパス | 1回8候補、要求候補・照合パスのそれぞれの合計UTF-8 12 KiB、単一パス4096 byte、URI原文16 KiBで候補全体の上限も適用、正規化後の深さ128成分。各JSON HTTP要求・成功応答は32 KiB、エラーは1 KiB。パスや件数の個別上限とは別に、JSONエスケープと検査値を含むシリアライズ済み応答を32 KiBの上限付きバッファへ書く。超過時は部分応答を破棄して既知の413 `size_limit` を返す。認証・所有の確認を入出力に先行させ、応答のために上限外のメモリーを確保しない。対象パスの解析や実IOの入力量を抑えつつ通常のドロップ最大8件を照合する。（F1、F7、A3） |
| 画面 | 調べる論理行は中心から各方向8物理行、8192セルまで。端末ごとに直近32論理行の検出結果を最大3秒保持し、物理接続・run・行キー集合・画面世代で破棄する。未完了の探索は端末ごとに1件で、次の要求は古い結果を無効にする。元パスの照合はキャッシュを使わない。（F1、F6、F17） |
| IOと状態 | 候補のcwd・URI・metadata照合は専用 `OperationPool::with_limit(2)` で同時2・待機なし・1操作5秒。候補一括は一つのジョブで期限を共有し、枠満杯時は明示拒否。FDのopen/stat/readは別の専用 `IoOwner` で既存coreと同じ同時4・待機8・1操作5秒。合計のblocking実行枠は最大6で、PTYやサーバーの型をartifacts coreへ持ち込まない。既存IoOwnerに汎用lookupのcallbackがあるとは仮定しない。対象側の稼働記録は全体64・WS当たり8。未消費の `prepared` と、受付済みで実処理や回収が続く `accepted` が枠を使う。未消費は30秒で失効する。終端の軽量記録は別枠で全体64・WS当たり8、最大60秒。対象側は合計128件まで。稼働枠満杯は429 `busy`。終端枠満杯では該当枠の最古の終端だけを破棄できる。パス・scope・FD等はIOの実収束を待って解放し、終端記録にはID・所有照合用識別子・状態・コード・期限だけを残す。起動引き渡し後の独立reapは専用4枠で所有し、軽量記録への移動を妨げない。（F12、F16） |
| ダウンロード | 本文のダウンロードは通常ファイル1件256 MiB。候補照合とOSで開く操作にはこの本文上限を適用しない。同時4本を対象サーバーB/直接サーバーで、同時4本を中継Aでも制限する。全体180秒、進行なし15秒。AがGETを受けてからB応答ヘッダーを確認するまでは、チャネル確立を含め最大5秒。ファイル側1 read 64 KiB、Aは読み進めるデータを最大64 KiBずつ引き渡し、既存muxの信用枠とHTTPのバッファで逆圧。downloadの受理後に限り対象HTTP接続の期限を同じ終了絶対時刻まで延ばす。通常のHTTP期限を維持する。256 MiBを保ちつつ低速の接続でも一定の余裕を確保し、停止した読取りが枠を保持し続けるのを防ぐ。（F5、F12〜F16） |
| 開く・入力 | opener子の枠4、受付後の起動応答を待つ時間は2秒、起動候補の再検査はIOの5秒枠。元パスの入力は既存の受理時から20秒・引用後8192 byteを共有する。開く・取得の応答待ちを端末入力の保留に流用しない。（F4、F21、A3、A8） |

## 振る舞いの詳細

### パス候補とOSでの解決

1. `NativeDisplay` が描画したスナップショットの有効なバッファと行順から論理行を構築する。各セルのテキストと開始・終了列を対応させ、結合文字と幅2をnativeのセル幅で扱う。幅0の継続セルを別文字として数えない。折り返し境界を越える候補をxtermの表示範囲へ戻す。行キーと `apply` 世代が一致しない行、切れた論理行の途中から現れた候補は返さない。
2. HTTP(S)のOSC 8と従来の修飾クリックを維持する。明示OSC 8の `file:` はnative style spanから別の候補として扱い、同じ範囲で平文より優先する。平文からは絶対・ホーム相対・相対パス、単純なファイル名、`:行[:列]` と括弧の行・列を取り出す。行・列は正の有界整数として表示上保持する。URLと重なる範囲や空白入りの平文名は拾わず、空白入りは明示file URIで扱える。 `a/` と `b/` は元名が見つからない場合だけ接頭辞を外して再確認する。OSの既定アプリへの引数は解決済みパスで、行・列ジャンプはアプリ共通の保証に含めない。
3. サーバーはgrantと対象runを捕捉してから有界workerで候補を解決する。相対パスは対象の所有PTYの現在のforeground cwdを使い、取得できない場合はその相対候補を利用不可にする。起動時cwdやOSC 7への暗黙の代用は行わない。古い履歴行も解決時のcwdを使う。絶対・ホーム相対はcwdが取得できない場合にも解決できる。 `~/` は対象サービスのOSユーザーのホームを取り、他ユーザー名の展開やシェル展開は行わない。
4. file URIは絶対Linuxパスで、空のauthority、`localhost`、対象側のOS hostnameと一致するauthorityに限る。OS hostnameはサービス側から取得し、Hostや転送ヘッダーに由来させない。userinfo/port/query/fragment、UNC形式、壊れたescape、NUL/C0/C1、出力に安全に渡せないパスを拒否する。percent decodeは一度だけ。URI構文上の裸のバックスラッシュを拒否し、デコード済みのLinux名ではバックスラッシュやコロンを許す。実在判定はOSユーザーの可読範囲の通常ファイル・ディレクトリを扱い、特殊ファイルを本文用FDやopenerで開かない。OSエラーや生パスを診断へ漏らさない。
5. 解決結果は、所有を再確認して世代が一致している候補だけを提示する。 `prepare` では対象候補を再取得して種別と実体の情報を記録する。選択時に候補が変わっていれば、古い結果と新しい対象を取り違えないよう失敗を表す。相対パスは解決で得た絶対名と検査値を使い、取得時の新しいcwdで読み替えない。

### 同一マシンと起動

- SSHは常にremoteでopenを拒否する。直接接続の手動 `local` は実TCPのremote/unknownに優先し、手動 `remote` は取得を選ぶ。 `auto` だけが `AcceptedPeer` の正規化したTCPアドレスの同一IPまたは双方loopbackを判定に使い、アドレス不明は取得へ進む。転送ヘッダーを実アドレスとして使わない。コンテナ、プロキシ、ポート転送で自動判定が実際の利用場所を表さない場合と上書きを文書化する。
- Linuxではサービスのデスクトップセッションと利用可能な `xdg-open` を使う。このworkはWSL用の `wslview` やWindows側opener連携を追加しない。実行するプログラムはサービス環境から選び、候補文字列をコマンド名やオプションに使わず、シェルなしで正規化した絶対パス一つをargvに渡す。辿った実体が通常ファイルなら、所有者・グループ・その他のいずれかの実行ビットが立っているものと、拡張子が `.desktop`、`.appimage`、`.run`、`.jar` のものを開く前に拒否する。拡張子はASCIIの大文字・小文字を区別せず、指定名とsymlinkを辿った実体名の両方を検査する。実行ビットのない通常の `.sh` や汎用データの `.bin` を拡張子だけで一律に拒否しない。通常ディレクトリの検索権限のビットにファイル用の実行拒否を適用しない。検査の直後も実体とrunを確かめる。外部アプリがOSパスを再解決して開くため、引き渡し後のアプリ内部までFD同一性を保証するものではない。
- 所有付きworkerが枠を予約し、候補の実体を検査する。開始直前に `BindingScope::publish_run` とアクション記録を同じ順で確認し、`prepared → accepted` を不可逆の受付点とする。取消前に受付済みなら起動試行と子の回収を継続する。受付前には取消・失効が勝ち、起動しない。引き続く `spawn` は所有者が一回だけ行う。新しいGUIが実際に画面を表示したとの判定には使わない。
- 子の上限4は待機中を含める。受付前に確保した専用reaperのスレッドが `std::process::Child` と枠を保持し、受付後は独立して `wait` する。reaperは起動後にShared、StateFiles、ログイン・runのleaseを保持しない。プロセス終了までの待機で通常サーバー停止を塞がず、停止で起動済みGUIをkillしない。サーバープロセス自体の終了時はOSの再親付けに従う。枠の新規取得は停止と同時に閉じる。
- 受付から最大2秒だけHTTPで状態更新を待つ。受付から2秒の応答時に終端へ達していなければ、spawn結果未判明の場合も、spawn済みで子の観測時間が残っている場合も `accepted` を返す。所有者は観測を継続する。spawn成功後は別に最大2秒だけ子の終了を観測し、下の状態遷移表に従う。一度もspawnを試していないことを示す既知の `open_unavailable` に限り、通常ファイルを同じ明示操作のダウンロードへ切り替える。一般の503 `unavailable`、中継・通信エラー、応答喪失、起動の拒否・失敗・結果不明ではダウンロードへの切り替えも再送も行わない。ディレクトリは開く経路のみを使う。

### 受付とダウンロード

```mermaid
sequenceDiagram
    actor User as 利用者
    participant Web as 配布Vue
    participant A as 接続元サーバー
    participant B as 対象サーバー
    User->>Web: 現在の候補を明示操作
    Web->>A: JSON prepare と現在のWS ID
    opt SSHを選択中
        A->>B: 現在のactorで有界JSON中継
        B-->>A: 用途固定の短命アクションID
    end
    A-->>Web: 準備結果
    Web->>A: 現在の操作を確認しanchorでGET
    opt SSHを選択中
        A->>B: 物理pinで固定GETを開始
        B-->>A: 受付と有界な本文
    end
    A-->>Web: HTTP attachmentの本文
```

- `prepare` と候補確認は外部効果を発生させない。Vueは明示操作のローカル世代・候補・対象・物理接続を捕捉し、応答後も現在の場合だけ意図したGETやopen POSTを送る。GETは同一オリジンのdownload anchorを使い、file準備が完了するまでの非同期でもその明示操作との対応を保持する。現在のChromiumではanchorを一度だけ起動する。anchor起動を試したIDでは、ブラウザーに遮断されたかを確実に判定できないため、可視リンクに戻したりGETを再送したりしない。結果を観測できない場合は標準のダウンロード一覧を案内する。アプリがanchor起動を一度も試していないと分かる分岐だけ、現在の操作に対する可視リンクを出して明示操作を受ける。保存先選択と保存完了は標準のダウンロード管理に従う。
- 直接のGETとBは同じ本文処理を使う。準備時の検査値と一致する通常ファイルをworkerで開き、ダウンロードに使うbasenameと既知サイズを確かめ、FDと本文枠を取得する。照合には準備時の論理パス・正規化パスとファイル種別/device/inode/size/mtime/ctimeを使う。既存 `SelectedFile` の内部walkは正規化済み絶対Linuxパスを `/` から辿る小さな入力分岐で再利用する。 `RelativePath` の公開契約は変更せず、検証済み成分列で既存のNOFOLLOW/NONBLOCK/CLOEXECとFD確認を使う。名前とFDを照合してから、run・認証・actor・期限が有効な同じ受付点で `prepared → accepted` に遷移する。保持FD以外へ読み替えない。 `BoundedFile` の生FDをworker外へ返さない。
- 受付後は `IoOwner` の通常読取りを64 KiBずつ呼び、ファイルの変更確認、サイズと前進、期限、所有を境界ごとに確認する。HTTPの `Content-Length` は既知の実サイズ、 `Content-Type: application/octet-stream`、 `Content-Disposition: attachment` と安全なASCII代替名およびUTF-8の `filename*`、 `Cache-Control: no-store`、 `Referrer-Policy: no-referrer`、 `X-Content-Type-Options: nosniff`、 `Content-Security-Policy: sandbox; default-src 'none'` を使う。元パスをファイル名ヘッダーに入れない。活性化する表示ページやリダイレクトに変換しない。
- Aは専用チャネルの所有タスクで、HTTP1接続とBの応答bodyを実際にpollし、A自身と現在のpin、callerの継続、muxの物理寿命を確認する。Bの成功応答は固定status/headers、単一の既知長と上限内のバイトのみを許し、AはBと共通の添付ヘッダー生成規則に従って単一の `filename*` をUTF-8として検証し、安全なbasenameと長さから添付ヘッダーを組み立て直す。Bの専用チャネルの成功応答には、GET受付点で検証した対象と所有WSを、内部ヘッダー `Soda-Terminal-File-Target: {workspace_id}/{pane_id}/{run_id}` と `Soda-Connection-Id: {ws_connection_id}` に一つずつ載せる。Aは正規のUUIDを検証して停止ハンドルに結び付けてから公開HTTPへ書き始め、両ヘッダーをブラウザーに渡さない。任意の上流ヘッダー、圧縮、redirect、trailer、既知長と異なる読み取りを透過しない。失敗応答は小さい定形結果に落とす。汎用 `request_once`、汎用 `to_bytes` 応答、JS全量保持を本文に使わない。
- Aのブラウザー側bodyがpollした分だけBを読み進める。有界HTTP/muxバッファと逆圧を維持し、本文1項目を越える独自キューを設けない。A・Bとも寿命を監視して認可を失えば未配信バイトを止め、FD、HTTP接続、mux枠、IO枠は実際に収束した時点で解放する。ブラウザー切断、明示取消、ログアウト、端末停止・run交代、物理切断、期限は所有者に通知する。中断時は短く終わった配信を成功扱いせずブラウザーにエラーを通知する。すでに渡したバイトやOS効果は回収できない。
- 本文の各pollで認証・対象・期限を確認し、輸送へ引き渡す直前にも所有を確認する。A→BのGET送信は既存 `MuxStream::install_send_fence/PhysicalWrite` にAのpin/callerを結び、B→Aの応答は専用チャネルでBのactor・WS・run・期限を同じphysical fenceに結ぶ。両端ともfenceのstrong ownerを本文生成後もチャネルのCloseと実収束まで保持する。清掃のCloseは失効した本文と区別する。既存bridge `OwnedIo` のactor確認だけではrunを囲えないため、Bの専用チャネルを追加する際にダウンロードの受理側からfenceを設定する。
- ブラウザーに直接返すA・ローカルのHTTP接続は、受理済みダウンロード1件に限る接続内のguardを `transport::serve` のextensionから設定し、`Connection: close` とする。HyperのBodyから読み終えた後も、接続側の非同期write/flush中にAではpinとcaller、ローカルではactor相当のWSと対象runを確認し、失効で接続を終了する。本文が空でもguardを使う。TLS/SSH・カーネルが先に受理したバイトは取り消せず、ネットワーク上での到着時刻までは保証しない。通常HTTPの他処理にファイル用guardを持ち越さない。`SocketIo` が現状このguardを持たない点、`bridge/stream.rs::install_send_fence` と `ws/publication.rs::Output` の寿命の持ち方を実装の起点とする。
- Aは同時4本の輸送に限り、scope・物理接続・action ID・callerに結び付く停止ハンドルを持ち、Bの成功ヘッダーで検証した対象と所有WSを登録する。Aのcancel POSTは認証とpinを確認し、キー、対象三つ、要求の `Soda-Connection-Id` が登録内容に一致するときだけAのpending write/flush guardを先に止める。該当ストリームの対象が検証待ちなら、B応答ヘッダー待ちの既存期限まで対象の確定を待つ。対象を確認できないときはAを止めず、同じpinでBに照合を委ねる。Aが検証済みの対象・所有WSの不一致は拒否し、A・Bを止めない。正常な一致ではBへのcancelの結果に依存せずAの停止を維持する。B送出済みでもAの最終flushがまだならAを止める。直接接続とBは対象側の同じ記録の停止信号を配信側と共有する。Aの停止ハンドルは輸送が実収束したら解放する。
- Aのstatus/cancelは同じキー、検証済み対象、所有WSが一致する記録を返す。 `transport` は観測がなければnull、検証済みの配信中は `{state: "streaming", code: null}`、停止・完了後は `{state: "sent" | "interrupted" | "failed" | "unknown", code}`。終端の輸送観測はA全体16件・最大60秒。満杯時は最古の終端だけを破棄し、パス・FD・停止ハンドルは記録に残さない。受付・履歴のB台帳は複製しない。同じキー・対象・所有WSと、現在のA側の認証・pinを検証できる場合に限り、Bから結果を得られなくてもAが確認した `transport` を `state: "unknown", code: null` と併せて返せる。取消でAの最終flushより先に停止信号を確定した場合は `transport.state: "interrupted"` とし、Bが `sent` を返してもWebにはAの中断を表示する。いずれの `sent` もブラウザー保存完了を意味しない。
- 画面の切替は未送信の操作を同期的に失効させる。送信後に古い画面から取消できる場合は古い物理bindのままcancelを試み、古い応答で新しい画面へ移動しない。取消後に旧物理接続を開き直さない。statusは既知IDの短い有界照会。アクションの受付・送出・中断はアプリ上の観測であり、ブラウザーによるファイルの保存完了と区別する。停止後などにstatus/cancelの現在grantやrunを照合できず、受付結果を確認できないときは結果不明とする。照合時のrun交代や接続切断から、起動や取得が未受付だったとは判定しない。受付後のopener効果を取消済み・未起動へ戻さず、再送・再取得を自動で行わない。

### 操作の状態遷移

| 用途・観測 | 状態と効果 |
|---|---|
| open、downloadの準備 | `prepared`。受付前の取消は `cancelled`。発行から30秒未消費なら `expired`。受付前の検査が失敗すれば `failed` と理由を返す。 |
| openの起動試行、downloadのGET受付点 | `prepared → accepted`。所有と用途を同じ受付点で確認する。openはここから一度だけspawnを試し、GETはここからHTTP本文を送出できる。 |
| openerのspawn失敗 | `failed`、`code: "open_failed"`。 |
| spawn成功後2秒以内に終了 | 終了コード0は `handed_off`、非0またはsignal終了は `failed` と `open_failed`。 |
| spawn成功後2秒の時点で子が生存 | `handed_off`。これはopenerへ渡した状態であり、GUI表示成功の判定には使わない。後に非0で終了しても状態を巻き戻さず、子の回収を続ける。 |
| 受付から2秒時点でopenが非終端 | spawn結果が未判明でも、spawn成功後2秒未満で子が生存していても `accepted` を返す。所有者が結果を追う。観測の継続が失われた場合だけ `unknown` を使う。 |
| downloadの全バイトを送出し最終flush成功 | 各送出側の `sent`。BodyのEOFだけでは確定しない。直接接続・Aは、ヘッダーと既知長すべてのwrite後にブラウザー向けHTTP輸送の最終flush成功を観測する。BはA向けにヘッダーと既知長を書き、`MuxStream::poll_flush` が送信キュー空かつ送信中フレームなしで成功した時点。空本文もヘッダーのflushを必要とする。Bの送出済みはAの送出済みやブラウザー保存完了を意味しない。Aは自身の輸送観測を別に返し、Bの台帳を変更しない。 |
| 受付後のファイル実体の変更・既知のローカルIOエラー | `failed`。実体の変更は `code: "changed"`、既知のローカルIOエラーは `code: "io_failed"`。公開HTTPのヘッダー送出後は本文を失敗として閉じ、コードは照会結果から得る。AはB側の原因を本文切断だけから推定しない。 |
| downloadの全体期限・進行なし期限 | `interrupted`、`code: "timeout"`。まだ送っていない本文を停止し、受理済みバイトを回収したとは扱わない。 |
| downloadの最終flush前に取消・切断を観測 | `interrupted`。Bの `sent` の後でも、Aに残る配信は中断できる。 |
| downloadの送出や最終flushの結果を観測できない | `unknown`。送出済み・中断・保存完了のいずれにも推定しない。 |

### 元パスを使う入力

`DataTransfer` の `text/uri-list` と `FileList` をdropイベント中に同期捕捉する。URIリストの空行・コメントを無視し、残りを順に検査する。他のテキストやファイル名から元パスを推測しない。グローバルのdrop防止は `Files` またはdrop時に確認したfile URIを対象とし、端末外でも通常のナビゲーションを抑止する。HTTP(S)のURIだけ、または平文だけをファイル扱いしない。dragoverではデータの読取りができない場合があるため、URIの種類の最終判断はdrop時に行う。ディレクトリの内容をアップロードする前提の入口とは区別し、URIだけで実在確認できるディレクトリをAC4の元パス経路に渡す。

未選択端末は既存どおり先に選択し、現在の接続・端末のrunを固定して単一の入力ジョブを入れる。ローカル判定でURIの全件を対象OSで照合し、FileListがあれば件数と対応順を照合し、各URIの論理basenameがFile名と一致し、実体が通常ファイルでサイズが一致することを確認する。URIだけの入力は内容のない分岐として持ち、空のFileを捏造しない。同じbasenameとサイズを持つFileが複数あり順序の対応を確かめられない場合は、全件を既存コピーへ渡す。照合に内容の全量ハッシュは要求しない。URIだけの入力はURI順を保つ。全件成功なら引用・空白で作った一つの貼り付けだけを送る。既存の保存path validatorと元パスの検証は区別し、貼り付けの引用/8192 byte/bracketed pasteの契約を共有する。

照合できない場合にFileListがあれば同じジョブの中で既存コピーを始める。SSH・リモート確定・file URIなしは元パスを照会せず従来のコピーへ進む。URIだけで照合できない場合は理由を示してパスを貼らない。取消、期限、端末失効を理由としてコピーへ進まない。FIFOの保持は最初のドロップから20秒で、照合やコピー開始時に更新しない。既存の入力回復・フォーカス・複数順序を保ち、Enterは生成しない。

### 画面とフォーカス

- 確認済みの候補に端末の修飾クリックを提供する。通常クリックで選択とコピーを維持する。hoverや候補の自動確認は取得を始めない。
- 端末の既存操作入口に「ファイルリンク」を加え、有効な表示範囲の候補からキーボードで選べる小さいモーダルを開く。標準のselect/listと別の「開く」「ダウンロード」確定操作を使い、選択移動だけでは起動しない。該当する方を表示し、リモートディレクトリは取得できない状態を示す。入口は通常端末とエージェント専用端末で共有する。
- モーダルを開いたら内部へフォーカスし、Tabを内側で循環、Escapeで閉じる。選択と確定のキーをPTYへ送らない。通常入力を止める `inputBlocked` と既存dropの `fileOwner` をファイルリンクの所有判定には転用せず、現在表示中の端末・run・接続epochと操作revisionで、自分が開いたモーダルだけを許す。別のモーダル、別ペイン、別操作への移動は失効とする。閉じると開始時点の操作がまだ現在の場合だけ入口へ戻す。ペインや接続が変わったら古いモーダルと結果を閉じ、新しいフォーカスを優先する。準備中・実行中はモーダルに「取り消す」を表示する。「取り消す」、Escape、閉じるは未送信の操作を失効させ、取得済みIDは同じ元のbindでcancelを試みる。IDが準備応答で遅れて返った場合も、新しい操作には適用せず、元のbindが使える場合にだけ取消を試みる。受付済みopenerを再起動したりkillしたりしない。設定は既存のブラウザー設定面に3択を置く。
- 操作状態は現在の短い通知・表示へ渡す。候補がない、開く機能が利用不可、拒否、処理中・取消・結果不明を操作の判断に必要な箇所で示す。ダウンロード済みかはブラウザー管理側に委ねる。

## ドメイン固有の考慮

- 現行Rustの通常ログイン、Origin/Host、UUID、物理runを使う。SSHの中継は明示した現物のA/Bとrealmのみに固定する。Web側の同一マシン設定は動作選択のために使い、認証やファイル可読性を増やさない。
- downloadの限定URLはHost/Originなど現行のHTTP admissionを通る。公開GETはFetch Metadataがある場合にsame-originだけを許し、どの場合も同じ通常セッションと一度だけのアクションIDを必要とする。Bは橋の物理actorと既存の端末セッションを使う。URL発行時にIDを持たない別セッション、古い物理ID、HEADや本体を伴うGETには消費させない。
- 停止中は新規受付を止める。読み取り・中継は実収束まで所有し、取下げと受付済みの効果を混同しない。開いた外部アプリの寿命は端末・サーバーの寿命と独立する。検証は隔離state・実PTY・実OpenSSH・配布Vueと隔離openerを使い、既存の実運用には触れない。Rust検証はAGENTS.mdの既存release targetと `--locked` を使い、負対照前の正対照バイナリを保存して再利用する。

## エラー処理 / 異常系

| 条件 | 処理 |
|---|---|
| 無効URI・存在しない・非対応の種別・サイズ超過 | 解決では候補ごとに定形結果を返す。開く・取得する要求はいずれも該当するエラーを返す。AC4の条件に従って元パスを使えない場合のコピーまたは通知を選ぶ。 |
| prepared期限・IO期限・上限・入出力エラー | 発行から30秒経過した未受付IDは、失効の軽量記録が残っている間は410 `expired`。保持期間終了または枠不足で記録を破棄した後は404 `not_found`。IOや待機の期限切れは504 `timeout`。受付後のopenerのHTTP観測待ち2秒はこの504に数えない。受付前の枠不足は429 `busy`、一般の利用不可は503 `unavailable`。受付後は状態遷移表に従う。 |
| 取消・物理切断・ログアウト・run交代 | 受付前は失効として閉じる。受付後はopenの所有済み試行・子回収を継続し、downloadは残りの読み取りを停止して実収束まで所有する。 |
| ファイル・リンク実体が差し替わる | prepareと開始の比較、開始直前のFD・path検査と本文読取り前後の確認で検出し、現行操作を停止する。別の実体へ透過的に切り替えない。 |
| 受付応答喪失・ブラウザー側の観測喪失 | 同じIDの既知結果を確認できる場合だけ有限に確認する。状態が確定しない場合は結果不明。自動再送しない。spawn未実施を示す既知の `open_unavailable` だけ通常ファイルの取得へ切り替える。 |

## 受け入れ基準との対応

- AC1: 実PTY出力に渡した絶対・相対・ホーム相対、行列付き差分名、OSC 8とHTTP(S)から、native行・折り返し・幅を通して候補を抽出する。対象OSで確かめた結果だけが現在の表示範囲で選べることを確認する。
- AC2: ブラウザー設定、物理TCPの実IP、対象のSSH bind、OS側の種別とopener可否を入力とする。ファイル・ディレクトリをOSで開く経路、同名別内容をSSHから取得する経路、別マシン扱い、利用不可時だけの通常ファイル取得を検証する。
- AC3: 通常cookie、現在WS・物理接続、workspace/pane/run、対象側OSの可読な実体、短命の準備記録を入力とする。採否の前後で取消が競合するfixtureと、差替え、応答喪失、終了、遅い転送、有界メモリー、実行対象の拒否、同一オリジンのHTML非実行を試す。
- AC4: dropイベントのfile URI順・FileList、各ファイルのサイズ、同一マシン設定と現在の入力列を入力とする。元パスは通常ファイル・URIだけのディレクトリを実PTYまで照合し、件数・順序・サイズ不一致やSSHでコピー、URIだけの不成立で通知を確認する。
- AC5: 固定配布物、隔離Chromium、同名別内容のA/B fixture、実OpenSSH・PTY、隔離openerを入力とする。結果のSHA・ファイル名・元のURL、コピー有無と順序、認証や対象切替後の実効果を観察し、上限と手順を文書化する。
- AC-I1: 描画済み候補と利用者の修飾クリックを入力とする。候補表示やhoverだけでopen POST/ダウンロードGETが発生しないことを検証する。
- AC-I2: ブラウザーの設定変更と、対象の応答・取消を入力とする。3択の反映、SSHでの固定、開始・取消・失敗の表示を確認する。
- AC-I3: 端末のアクセシブルな入口からのキー操作、候補選択、別の確定操作を入力とする。フォーカス移動だけで起動せず、明示操作を起点に実ブラウザーが取得することを確認する。
- AC-I4: 利用者のペイン・マシン変更、取消、遅延したstage応答を入力とする。未受付なら効果なし、受付済みならAC3の状態を保ち、古い応答が現在のフォーカスや入力先を変えない。
- AC-I5: 通常キー、IME、テキスト・画像の貼り付け、HTTP(S)とファイルのドロップを入力とする。操作画面のキーをPTYへ漏らさず、既存入力と元パスまたはコピーが同じ順で実PTYに届くことを確認する。

## 作業分解と独立点検の論点

一つのwork内で、(1) パス型・対象run・IOと小さい制御、(2) ローカルopenerと受付・回収、(3) 直接とSSHの専用ダウンロード、(4) Vueの候補・設定・確定と元パスFIFO、(5) 配布E2E・文書に分けられる。権限、効果受付、直結/SSHの有界中継と物理終了、画面と入力所有の項目をtaskcheck対象にする。文書・試験の追加だけは全体点検に載せる。専用チャネルとアクション状態は共通プロトコル4.5の境界・状態遷移の検討に当たり、現行の分割で直接tasksへ進めるか、独立点検後にrootがarchitecture工程の採否を決める。
