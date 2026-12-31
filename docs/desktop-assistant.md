# Linuxのデスクトップアシスタント

LinuxでGTK 3の開発ライブラリを用意し、`cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui` でビルドします。実行先にはGTK 3の実行ライブラリが必要です。

WSL2 + WSLg 環境では、既検証の隔離 Linux X11 環境と同様に `GDK_BACKEND=x11`（`DISPLAY=:0` 等）を指定することで、`portrait`・`portrait --live`・`settings`・`notices`・`conversation`・`reminders`・`screenshot` の 7 画面すべてが実機 WSLg XWayland 上で動作し、`SODA_SESSION` 認証での隔離サーバー接続と「閉じる」での正常終了（終了コード 0・サーバー側 PTY 継続）に対応します。WSLg ネイティブ Wayland（`GDK_BACKEND=wayland`）は対象外のため `GDK_BACKEND=x11` を指定してください。

## 立ち絵を表示する

`soda-desktop-assistant portrait` で女性船長を表示します。男性船長は `captain-male`、女性船長は `captain-female`、ロボット船長は `captain-robot`、操舵室アイコンは `sodashitsu-icon` を指定します。アイコンのSVG表示にはGdkPixbufのSVGローダーが必要です。

```sh
soda-desktop-assistant portrait --character captain-robot --size 192
```

大きさは立ち絵の長辺で64〜512、既定値は192です。立ち絵だけの窓はサーバーや認証なしで起動でき、「閉じる」で終了します。

### カスタム素材を取り込んで立ち絵に使う

`soda-desktop-assistant materials` でログイン不要の素材管理ウィンドウ（「素材の取り込み」）を開き、PNG・JPEG・WebP・GIF 画像（上限 8 MiB、PNG は一辺 4096 画素・合計 16,777,216 画素まで、最大 64 件、シンボリックリンク・不正形式・破損ヘッダーは拒否）を `$XDG_DATA_HOME/sodashitsu/materials`（ディレクトリ `0700`・ファイル `0600`）へ取り込めます。ファイル選択ダイアログを取り消した場合や形式エラー時は既存素材および設定ファイルを変更しません。

CLI からも同じ操作を行えます。

```sh
soda-desktop-assistant materials import /path/to/image.png --label "カスタム立ち絵"
soda-desktop-assistant materials list
soda-desktop-assistant materials use <material_id>
soda-desktop-assistant portrait [--material <material_id>] [--size 192]
soda-desktop-assistant materials clear
soda-desktop-assistant materials remove <material_id>
```

関連づけられた素材は `desktop.json` の `portrait.custom_material` へ保存され、次回の `soda-desktop-assistant portrait` で表示されます。明示の `--character` は保存済み素材より優先され、保存済み素材が削除・欠損している場合は組み込み立ち絵へ安全にフォールバックします（実機検証: `DISPLAY=:98 dbus-run-session -- /usr/bin/python3 scripts/smoke_desktop_materials.py`）。

## 担当の状態を立ち絵で見る

通常のログインセッションを `SODA_SESSION` に渡し、`soda-desktop-assistant portrait --live --url http://127.0.0.1:4400` を実行します。保存済み接続先があれば `--url` は省略できます。素材と大きさは静的な立ち絵と同じように選べます。

このインストール専用の担当の状態を文字で表示します。「入力できます」は入力可能、「入力不可」は作業中や確認待ちなどを表します。担当がいない、停止済み、通信断、認証が必要な場合も区別します。状態の確認だけでは担当の開始・停止や送信は行いません。

Alt+Tab などで立ち絵の窓を選ぶと、Tab・Shift+Tab で操作を選び、Space または Enter で実行できます。移動中は矢印キーで10ピクセル、Shift を押しながらでは1ピクセルずつ動かせます。

「会話を開く」で専用会話を開きます。会話窓は一つずつ開き、開始や停止は会話窓で明示的に行います。「移動」ではドラッグまたは矢印キーで位置を変え、Enter で確定、Escape で取り消せます。「動きを抑える」はこの立ち絵を開いている間に適用され、システムのアニメーション抑制設定にも従います。閉じるか Escape で立ち絵を終了しても、会話窓と担当の実行は続きます。

## X11・Waylandのスクリーンショットを保存する

`soda-desktop-assistant screenshot` を実行し、X11 ではモニターを選んで「取得」を押します。Wayland では「取得」を押すと XDG Desktop Portal（`org.freedesktop.portal.Screenshot`）を通じて権限と対象を選びます。プレビューを確認し、「破棄」で取り消すか「PNGを保存…」で出力先を選びます。X11 でモニターを選べる時間は一覧を開いてから30秒です。期限切れやモニターの変更後は「一覧を更新」で再選択できます。

取得上限は一辺8192画素、合計16,777,216画素、PNG 8 MiBです（Wayland ポータルからの入力は `O_NOFOLLOW | O_NONBLOCK`・32 MiB 上限・チャンク検証で安全に読み込みます）。既存ファイルは保持します。保存先の確定前に取消・権限拒否・終了した場合はファイルを作りません。確定後に窓を閉じると、保存結果を待ってから終了します。X11・Waylandセッションで利用でき、ログインは不要です。

Windows 11（`x86_64-pc-windows-msvc`）では、`cargo build --release --locked -p sodashitsu-desktop-assistant --features native-windows-capture --bin soda-desktop-screenshot` で生成される `soda-desktop-screenshot.exe` により、ログイン不要でネイティブ Win32 ウィンドウ「画面取得」を開き、実モニター一覧（`EnumDisplayMonitors`・物理画素寸法）の選択・更新（未取得時は 0 回取得）、明示の「取得」（30 秒選択期限・1 回限定・`SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` および失敗時非表示フォールバックによる自窓非混入・一辺 8192 画素／合計 16,777,216 画素／PNG 8 MiB 上限・メモリ内プレビュー）、および「PNGを保存…」（`create_new(true)` による既存ファイル非上書き保存）と「閉じる」／`WM_CLOSE`（未保存データ破棄・終了コード 0）を利用できます（実機検証: `python3 scripts/smoke_windows_screenshot.py`）。Wayland 画面取得（`T10.03.wayland-capture`）・macOS 画面取得（`T10.03.macos-capture`）・録音・素材取り込み・OS 読み上げは別範囲です。

## エージェントの待機通知を見る

認証済みのローカル操舵室から、指定したワークスペースで入力を待っているエージェントをLinuxのネイティブウィンドウに表示します。行にはペインと現在の端末実行の短縮IDが出ます。「入力待ち 0件」は、現在の待機を取得して該当する行が無かった状態です。切断や認証の失敗時は接続状態を表示します。

ローカルサーバのURLとワークスペースUUIDを指定します。起動する環境には `soda_rust_session` の値を `SODA_SESSION` として渡してください。

```sh
soda-desktop-assistant notices --url http://127.0.0.1:4400 --workspace "$workspace_uuid"
```

通知ウィンドウを閉じると、このウィンドウの管理接続が終了します。接続先にもう一度ログインした場合は新しいセッションでウィンドウを開きます。

待機の行で「先送り」か「対応済み」を選べます。判断は操舵室のWeb通知と通常のLinux端末版にも反映されます。「先送り」の行からも「対応済み」にできます。「対応済み」の待機は一覧から消え、新しい入力待ちは別の行になります。保存中に切断して結果が不明な場合は、追加の判断を送る前に通知ウィンドウを開き直してください。

「入力待ち」と「先送り」の各行にある「端末を開く」で、その通知の実行を専用窓に開けます。通知の状態を確認した後でWebViewを起動し、専用窓のログインを求めます。専用窓と通知ウィンドウは別々に閉じられ、端末の実行はサーバー上で続きます。すでに解消した通知を選んだ場合は通知ウィンドウに状態を表示します。

この操作を使うには、「操舵室を独立したWebViewで開く」の手順でWebView専用バイナリをビルドし、`soda-desktop-assistant` と同じディレクトリに置いてください。

## 会話をネイティブウィンドウで読む

GTKの会話ウィンドウでは、このインストール専用の Claude Code または Codex を開始して会話できます。待機通知と同じ `SODA_SESSION` を使います。

```sh
soda-desktop-assistant conversation --url http://127.0.0.1:4400
```

種類を選び「開始」を押します。Linux では、直接起動できるネイティブ ELF の実行ファイルがサーバーの PATH にある種類を利用できます。任意のスクリプトや Node ラッパーは対象外です。これらは通常の端末で利用してください。入力できる状態になったら「本文を編集」から複数行の本文を入力し、「送信」または Ctrl+Enter で送ります。Enter は改行、Tab は部品間の移動です。作業中や確認待ちでは送信できません。端末側で状態を確認してください。

「停止」は確認画面を開き、取消や Escape では停止しません。停止後に開始すると、以前のペインを残して新しい実行を作ります。窓を閉じても実行は続きます。通信が途切れて操作結果が不明になった場合、窓は現在の状態と操作結果を読み直します。結果が不明のままなら「結果不明のまま戻る」で保留を解除できます。必要な操作は状態を確認してから改めて行ってください。

既存の固定 run の会話を閲覧する場合は、ワークスペース・ペイン・run の完全な UUID をすべて指定します。

```sh
soda-desktop-assistant conversation --url http://127.0.0.1:4400 \
  --workspace "$workspace_uuid" --pane "$pane_uuid" --run "$run_uuid"
```

メッセージを時系列のテキストとして表示します。「更新」で新しい本文を確認し、「続きを読む」が出たときは続きのページを読みます。表示に保持するのは最新100件かつ合計1 MiBまでです。出所が変わると新しい会話を読み直します。閉じても端末の実行は続きます。

## 通知と会話の接続先を保存する

`soda-desktop-assistant settings` で設定ウィンドウを開き、`http://127.0.0.1:4400` や `http://[::1]:4400` のように、このPCの数値ループバックURLとポートを入力して保存します。

以降は `--url` を省略して通知・会話ウィンドウを開けます。明示した `--url` が優先されます。接続先の変更は次に開く窓から反映されます。通知・会話を開く際は、選んだ接続先の認証済みセッションを `SODA_SESSION` で渡してください。

設定には接続先、立ち絵の素材・サイズ・動きの抑制、音声のプロファイル・話者・有効とミュートを記録します。保存場所は `$XDG_CONFIG_HOME/sodashitsu/desktop.json` です。`XDG_CONFIG_HOME` に絶対パスが設定されていないときは `$HOME/.config/sodashitsu/desktop.json` を使います。接続先が空でも外見を保存できます。設定は次に開く窓から適用され、開いている窓は起動時の設定を使い続けます。立ち絵の `--character` と `--size` は明示した項目だけ保存値に優先します。連動立ち絵では保存した動きの抑制に加え、システムの抑制設定も尊重します。

「保存」は押した時点の値を保存し、その後の編集は草稿として残ります。「変更を取り消す」は最後に確認できた保存値に戻します。再読込みでは草稿を残すか破棄するかを選べます。別窓との競合や保存結果を確認できない場合は再読込みして最新値を確認し、必要なら明示的に保存してください。書込みに失敗した場合は同じ窓で再試行できます。未保存の変更があるまま閉じると、破棄するか編集に戻るかを確認します。

保存中に窓を閉じると、アプリは保存処理の結果を待って終了します。閉じたあとに保存に失敗した場合は、標準エラーに理由を出して終了コード1を返します。

## 操舵室を独立したWebViewで開く

Linuxでは、GTK 3とWebKitGTK 4.1の開発ライブラリを用意してWebView専用バイナリをビルドできます。実行先にも対応する実行ライブラリが必要です。

```sh
cargo build --release --locked -p sodashitsu-desktop-assistant \
  --features native-webview --bin soda-desktop-webview
soda-desktop-webview --url http://127.0.0.1:4400
```

サーバのアドレスにはこのPCの数値ループバックとポートを指定します。WebViewの中では通常の操舵室のログインと端末を使います。「閉じる」でWebViewを終了しても、サーバと実行中の端末は継続します。窓の認証セッションはその窓に保存されるため、開き直したときはログインしてください。

ローカルのLinux X11セッションで画像を貼り付けるには、`xclip` を用意し、操作したい端末をクリックしてから窓の「画像を貼り付け」を押します。対応形式はPNG・JPEG・GIF・WebPで、上限は16 MiBです。画像をサーバに保存し、そのファイルパスを元の端末実行へ入力します。取得には最大2秒を使い、取得中に対象の端末・接続・画面が切り替われば結果は破棄されます。通常の端末キーはそのまま使えます。

Linux WaylandセッションでGTKがWaylandに接続しているときは、`wl-clipboard` の `wl-paste` と `wayland-utils` の `wayland-info` を用意して同じボタンを使います。単一の座席があるSwayで動作を確認しています。座席を一つに特定できないときや、アプリ起動時に接続済みの `WAYLAND_SOCKET` を渡した場合は、画像を取得できません。

Linux X11のFcitx5/Mozcでは、端末をクリックして日本語を変換できます。確定した文字が端末へ届きます。「画像を貼り付け」は変換の確定後に使えます。

WSL2 + WSLg 環境では、XWayland 経由の `GDK_BACKEND=x11`（`DISPLAY=:0` 等）で通常 WebView（`操舵室 WebView`）および固定 run 専用窓（`エージェント端末 WebView`）を起動します。ローカル X11 の `xclip` を用いた「画像を貼り付け」（PNG・JPEG・GIF・WebP、`POST /api/v1/panes/{id}/clipboard-image`）、同一オリジン境界、および「閉じる」での正常終了（終了コード 0・WebKit 子プロセス回収・サーバー側 PTY 継続）に対応します。また、既検証の Linux X11 WebKitGTK 環境と区別した追加提供環境として、WSL2 + WSLg（`GDK_BACKEND=x11`）の `soda-desktop-webview` でも Rust 拡張および Node.js JS 拡張のメインアプリ表示（承認前未起動→承認→UI 操作→通常閉鎖・再ログイン後の状態維持→無効化時の旧実行アクション拒否および状態反映→通常閉鎖後のサーバー・別セッション PTY 継続）に対応します。WSLg のネイティブ Wayland（Weston / `GDK_BACKEND=wayland`）では WebKitGTK の描画・読込が進行しないため非対応とし、WSL 上では `GDK_BACKEND=x11` を指定してください（SSH 接続先では引き続きローカルクリップボードを読みません）。

Windows 11（`x86_64-pc-windows-msvc` + Microsoft Edge WebView2 Runtime）では、`cargo build --release --locked -p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview` で生成される `soda-desktop-webview.exe` が Linux 版と同一の CLI 契約（`--url http://127.0.0.1:PORT` および専用窓 `--workspace UUID --pane UUID --run UUID`、不正引数・非ループバック・非正規 UUID は終了コード 2）およびセキュリティ境界（インプライベート `with_incognito(true)`・DevTools 無効 `with_devtools(false)`・新規ウィンドウ/権限拒否・ループバック同一オリジンおよび専用窓固定 URL 制限）で動作します。通常窓（`操舵室 WebView`）での日本語 IME 入力・クリップボード PNG 画像貼り付け（`POST /api/v1/panes/{id}/clipboard-image`）・OSC 1337 端末内画像表示、専用窓（`エージェント端末 WebView`）での同一 run PTY 継続、および `WM_CLOSE` による終了コード 0 の正常終了と再起動時の資格非残存に対応します（実機検証: `python3 scripts/smoke_windows_desktop_webview.py`）。さらに、同バイナリは Windows 11 WebView2 上での Rust 拡張および Node.js JS 拡張のメインアプリ専用窓ライフサイクル（未認証 401・承認前未起動→承認→サンドボックス iframe 内の実ポインター操作による状態更新→`WM_CLOSE` 正常終了・PTY/拡張継続→同一 `WEBVIEW2_USER_DATA_FOLDER` 再起動時のインプライベート再ログインと永続状態維持→無効化時の UI 失効・旧 run `POST /api/v1/displays/action` の HTTP 404/409 拒否→最終終了後のサーバー・PTY 継続）にも対応します（実機検証: `python3 scripts/smoke_windows_extension_webview.py`）。会話からの拡張操作（`T7.14.conversation`）、通知からの拡張遷移（`T7.14.notification`）、macOS（`T7.14.macos`）、およびネイティブ GTK 代替 UI（`T10.01.windows`）は別範囲です。

### 一つのエージェント端末を開く

ワークスペース・ペイン・現在の実行の完全なUUIDをそろえて指定すると、その実行の端末を専用窓で開きます。

```sh
soda-desktop-webview --url http://127.0.0.1:4400 \
  --workspace "$workspace_uuid" --pane "$pane_uuid" --run "$run_uuid"
```

窓のログイン後、指定した実行の表示・キー入力・画像の貼り付けを使えます。接続が戻ったときは同じ実行を確認して表示を再開します。指定した実行が終了した場合は専用窓に状態を表示します。実行し直した端末を使う場合は新しい実行のUUIDで窓を開いてください。


### リマインダーの音声

Linuxでは `soda-desktop-assistant reminders [--url http://IP:PORT] [--voice-profile /absolute/profile.json]` でリマインダーを開けます。通常のログインセッションを使い、予約・本文表示・確認済みの操作は音声の有無にかかわらず利用できます。端末ごとのIDはデスクトップの設定先に保存されます。保存結果が不明な場合は自動再送せず、一覧を更新して確認してください。

「新しい予約」で日付（`YYYY-MM-DD`）、時刻（`HH:MM` または `HH:MM:SS`）、見出しと本文を入力して保存します。日時はこの端末のローカル時刻で、現在より後から366日以内です。存在しない時刻や二通りに解釈できる時刻は指定できません。予約一覧の「削除」で不要な予約を削除できます。到着前に削除すると届きません。到着後に元の予約を削除しても、届いた本文は残ります。

届いたお知らせの「本文を開く」から本文を読み、「確認済みにする」で明示的に未確認一覧から外します。本文を閉じるだけでは確認済みになりません。端末のインストールごとに一覧が分かれるため、同じ接続先を使う別の端末ではそれぞれの一覧を確認します。

保存・削除・確認の応答が失われた場合は結果不明として表示し、自動では再送しません。画面の更新で現在の一覧を読み直し、対象が今あるか確認できます。「結果不明のまま一覧に戻る」で画面に戻り、必要な場合は最新一覧から新しく操作してください。現在の一覧だけでは元の操作が成功したか判定できない場合もあります。

音声を使う場合は、8 KiB以下の通常のJSONファイルを絶対パスで指定します。次のパスはインストール先に合わせて変更してください。

```json
{"schema":1,"python":"/usr/bin/python3","assets_dir":"/absolute/voice-assets","runtime_dir":"/absolute/voice-runtime","data_dir":"/absolute/voice-data","core_version":"0.17.1","speaker":8,"python_path":"/absolute/voice-python","device":"default"}
```

`python_path` と `device` は省略できます。Python、CORE とモデル、音声資産は利用者が事前に用意してください。設定窓は自動ダウンロードや自動起動をしません。設定窓の「選ぶ…」でプロファイルを選び、「話者一覧を取得」で明示的に一覧を読み込めます。話者を選ばなければプロファイル内の既定話者を使います。「試し聞き」は保存前の草稿を使い、自動読み上げが無効でも実行できます。ミュート中は解除してから試し聞きしてください。「停止」は進行中の取得や試し聞きを止め、終了後に再試行できます。これらの操作はプロファイル自体を書き換えません。

リマインダーは保存したプロファイルと話者、有効・ミュートを初期値にします。明示 `--voice-profile` は保存したプロファイルと話者の組を置き換え、指定ファイルの話者を使います。有効・ミュートは保存値を使い、窓内の切替はその窓だけに効きます。有効にした後の新着だけを読み上げ、初回取得・再接続時に既に届いていた本文は読み上げません。「ミュート」や「音声を停止」、窓を閉じる操作で再生を停止できます。音声設定や再生に問題があるときは窓の音声状態に表示します。

### 会話窓からの拡張専用操作（T7.14.conversation）

対象ペインを指定して起動した会話窓（`soda-desktop-assistant conversation --url http://IP:PORT --workspace <UUID> --pane <UUID> --run <UUID>`）から、承認済みで稼働中の拡張が提供する専用操作（`plugin-operations`）を直接実行できます。

- **対象一致検証**: 操作一覧の取得（`拡張操作を更新`）および実行（`拡張操作を実行`）の前に、`GET /api/v1/panes/<pane_id>/status` で対象ペインが `running` かつ起動時の `run_id` と一致することを検証します。ペインが終了または別 `run_id` へ切り替わっている場合は「対象不一致」として拒否し、拡張を呼び出しません。
- **操作実行と結果確認**: `拡張操作` から操作を選び、`拡張操作引数`（JSON オブジェクト、空欄時は `{}`）を指定して `拡張操作を実行` を押すと、サーバーの `/api/v1/plugin-operations/call` と `/api/v1/plugin-operations/operation` を通じて結果を取得し、`拡張操作結果` へ表示します。
- **拡張専用窓への導線と回収**: `拡張専用窓を開く` で同一接続先の `soda-desktop-webview` を起動して更新後の拡張画面を確認できます。会話窓を閉じるとバックグラウンド接続と起動した子プロセスを回収して終了します（サーバー側の PTY および拡張 `run_id` は継続します）。
- **非対象範囲**: macOS（`T7.14.macos`）は別範囲です。通知から拡張へ進む導線については次節を参照してください。

### 通知から拡張へ進む（T7.14.notification）

承認済み拡張は NDJSON RPC の `notice.publish` / `notice.revoke` で有界通知（全体最大 64 件・run あたり最大 8 件・既定 TTL 300 秒）を発行・失効できます。拡張の停止・無効化または TTL 経過時にはサーバー側で自動失効します。

- **HTTP 入口**: `GET /api/v1/extension-notices`（有効な拡張通知一覧）および `POST /api/v1/extension-notices/confirm-open`（`(notice_id, extension_key, run_id)` の有効性確認：`current` / `stale`）。未認証リクエストは HTTP 401 で拒否します。
- **通知窓からの遷移**: `soda-desktop-assistant notices --url http://IP:PORT --workspace <UUID>` の通知窓（`操舵室の待機通知`）で `拡張通知を更新` を押して通知一覧を取得し、`拡張通知` から対象を選んで `拡張へ進む` を押すと、サーバーへ `confirm-open` を問い合わせます。`current` の場合のみ `soda-desktop-webview` を起動・追跡（窓閉鎖時に回収）し、失効済みの場合は「この拡張通知は失効しました」を表示して専用窓を開きません。
- **非対象範囲**: macOS（`T7.14.macos`）は別範囲です。

### デスクトップ全体の外見・窓レイヤー・トレイ常駐設定（T10.01.settings-actions）

`soda-desktop-assistant settings` の設定窓から、従来の接続先・立ち絵・音声設定に加え、デスクトップ全体の外見と窓の挙動を `desktop.json`（現行 schema 1、`0600`）へ保存できます。

- **デスクトップテーマ（`appearance.theme`）**: `system`（システム）／`light`（ライト）／`dark`（ダーク）。設定窓および立ち絵窓へ GTK の `gtk-application-prefer-dark-theme` として反映します。
- **窓レイヤー（`appearance.window_layer`）**: `normal`（通常）／`always_on_top`（常に手前）。設定窓および静的／連動立ち絵窓へ `set_keep_above` として反映します。
- **トレイ常駐設定（`appearance.tray_enabled`）**: `true` / `false` の設定値を `desktop.json` へ永続化し、再起動時に設定窓へ復元します。
- **厳格検証（fail-closed）**: 未知のテーマ値・窓レイヤー値・未知フィールドを含む `desktop.json` は拒否して読み込みエラーを表示し、元の設定ファイルを上書きしません。Windows／macOS のネイティブ設定（`T10.01.windows` / `T10.01.macos`）は別範囲です。

## OS 音声合成の読み上げと停止（`soda-desktop-speech` / `os-speech`、`T10.03.os-speech`）
- **エントリ**: 独立バイナリー `soda-desktop-speech`（Linux / Windows 両対応）および Linux `soda-desktop-assistant os-speech` から、OS 標準の音声合成エンジンによる音声一覧取得・読み上げ・即時停止を行えます。
  - `soda-desktop-speech voices`: 利用可能な OS 音声一覧を 1 行 JSON（`{"backend":"...","voices":[...]}`）で返します。
  - `soda-desktop-speech speak --text <TEXT> [--voice <NAME>] [--rate -10..10] [--volume 0..100] [--out-wav <PATH>] [--timeout-ms 1000..120000]`: 既定オーディオデバイスまたは指定 WAV ファイルへ合成し、完了時は exit `0`（`{"status":"completed",...}`）を返します。読み上げ中に標準入力へ `stop` 行を送ると子プロセスを即座に終了・回収し、exit `0`（`{"status":"stopped",...}`）で戻ります。
- **入力・ファイル境界と終了コード**: 本文は 1..=4096 UTF-8 バイト（`\n`/`\r`/`\t` 以外の制御文字・NUL 拒否）、音声名は 1..=128 バイト（制御文字拒否）。不正引数・範囲外は exit `2`、存在しない音声名・既存 WAV 上書き・シンボリックリンク・親ディレクトリ不在・OS エンジン未導入は exit `1`（構造化 JSON エラー）で拒否します。
- **提供範囲と非対象**: Windows 11 実機では SAPI（`Microsoft Haruka Desktop` / `Microsoft Zira Desktop`）で音声一覧・実デバイス再生・途中 `stop` 停止（残留子プロセス 0）・非無音 PCM WAV 出力・既存保護を検証済みです。Linux では `espeak-ng` / `espeak` / `spd-say` を検出し、未導入環境では捏造成功せず `backend_unavailable`（exit `1`）を返します。macOS（`say` 実機）および Python VOICEVOX（`T10.04.*`）・録音（`T10.03.audio-recording`）は別範囲です。

## ネイティブ録音窓と録音 CLI（`soda-desktop-assistant record` / `soda-desktop-recorder`、`T10.03.audio-recording`）
- **Linux GTK3 録音窓 (`soda-desktop-assistant record [--output PATH]`)**: 窓タイトル `"操舵室の録音"` に `デバイス`・`録音開始`・`停止`・`取消`・`保存`・`閉じる`・状態／確認表示ラベルを備えます。`Idle` → `録音開始` → `Recording` → `停止` → `Reviewing`（サンプル数・長さ ms・ピーク絶対値を確認）→ `保存`（`OpenOptions::create_new(true)` + `0600`、既存ファイル／シンボリックリンク時は保存拒否し元ファイルを保護）または `取消`（破棄して `Idle` へ復帰）、`閉じる` で子プロセスを回収して終了コード `0` で終了します。
- **クロスプラットフォーム録音 CLI (`soda-desktop-recorder`)**: `devices`（1 行 JSON で実録音デバイス一覧）、`record [--device INDEX] [--max-ms 200..60000] [--out-wav PATH]`（16 kHz / 16-bit モノラル PCM、最大 60 秒 / 1.92 MiB、`--out-wav` 指定時は録音開始前に既存ファイル・シンボリックリンク・親ディレクトリを検査して違反時は即時 exit `1`、stdin `stop` で停止＆確認情報付き保存、stdin `cancel` で破棄しファイル未作成）。不正引数・範囲外は exit `2`、デバイス不在・既存保護・失敗は exit `1`。
- **提供範囲と非対象**: Windows 11 実機では Win32 `winmm`（`waveIn*` + `WaveInGuard` RAII）により実ハードウェアマイク列挙・実録音・途中停止・WAV 保存・既存非上書き保護・取消を検証済み、Linux X11 では実 GTK3/AT-SPI 窓での開始／停止／確認／保存拒否／取消／終了を検証済みです。macOS（AVAudioEngine / CoreAudio 実機）は別範囲です。

## Windows 11 ネイティブ表示ウィンドウ（`soda-desktop-assistant-win.exe`、`T10.01.windows`）
- **4 種ネイティブ Win32 窓**: `portrait`（`"操舵室の立ち絵"`、`--always-on-top` 時 `WS_EX_TOPMOST`）、`notices`（`"操舵室の待機通知"`、`SODA_SESSION` 認証済み `/api/v1/extension-notices` 取得）、`conversation`（`"操舵室の会話"`、`SODA_SESSION` 認証済み `/api/v1/panes/{pane}/status` の `run_id` 照合）、`settings`（`"操舵室の設定"`、schema 1 `desktop.json` の厳格 fail-closed 読込／原子的保存）。
- **境界と非対象**: 不正引数・非ループバック URL・未設定 `SODA_SESSION` は exit `2`、認証拒否は exit `3`、未知 schema / 破損設定 / `run_id` 不一致は exit `1`（元ファイル不変更）、`WM_CLOSE` で exit `0`。macOS（`T10.01.macos`）および Windows タスクトレイ常駐アイコン本体は別範囲です。

### Windows で通知・返信を A.I.VOICE、A.I.VOICE2、VOICEVOX、VOICEROID2 に読み上げてもらう

1. 各エンジンの利用条件と動作を確認し、Windows で環境変数 `AIV_TOKEN` に空白なしの印字可能 ASCII 24 文字以上のランダムな値を設定します。その環境で共通 CLI の `aivctl.exe hub --config voices.json --port 17863` を起動します。設定ファイルの `voices` に、各話者の `engine`（`aivoice1`、`aivoice2`、`voicevox`、`voiceroid2`）、表示名 `name`、エンジン側の `speaker` と、全エンジンで重複しない整数 `id` を指定します。一度使った ID を別の話者に割り当てないでください。話者一覧は登録内容を示します。合成可能かどうかは試聴で確認します。
2. Windows アシスタントの起動環境に `SODA_AIV_PORT`（例 `17863`）と `SODA_AIV_TOKEN`（Hub の `AIV_TOKEN` と同じランダムな値、空白なしの印字可能 ASCII 24 文字以上）を渡します。接続はループバック限定です。Bearer 認証を付けるのは指定ポートだけです。このポートを他サービスと共用しないでください。トークンは設定に保存されないので、再起動時も同じ環境変数を指定します。
3. 設定の「外部音声」→「Bridge :17863」→「話者取得」を選びます。登録されているエンジンのボタンが表示されます。エンジンを選び、◀ と ▶ で話者を切り替えます。「テスト再生」で聞き、結果表示を確認してから設定を保存します。「ボイス追加設定」の「読上げ停止」で試聴も止められます。
4. 接続先、選択中のエンジン、話者 ID と切り替え前の各エンジンの話者 ID が保存されます。再起動後の自動読み上げには保存済みの選択を使います。別の声を選ぶときは「話者取得」をもう一度押します。Hub を通さず VOICEVOX に接続するには「:50021」などの専用ポートを選びます。

VOICEROID2 は A.I.VOICE2 と別のエンジンとして扱います。同名の声にも別の ID を割り当ててください。VOICEROID2 では専用の空の Editor を起動し、Hub の設定で `voiceroid2` に対象プロセスの `pid` と入力欄の `text_id` などの自動操作情報、`jobs` に作業フォルダーの絶対パスを指定します。Editor を起動し直した場合は PID を再確認してください。製品版での合成・再生は未検証です。

共通 Hub は API v1 対応版を利用してください。「話者取得」は認証付きの `GET /api/v1/voices` から `id`、`engine`、`name` の一覧を読み取ります。試聴と通常の読み上げでは、選択したエンジンと話者 ID をこの一覧と照合し、`POST /api/v1/synthesis` へ `{"engine":"aivoice2","speaker_id":2000,"text":"こんにちは。"}` のような JSON を送り、返された WAV を再生します。本文は URL に含めません。VOICEVOX への直接接続では引き続き `/speakers`、`/audio_query`、`/synthesis` を使います。

設定変更などで不一致になったときは話者を再取得して選択を確認し、保存し直してください。接続に失敗したらポート、トークン、各エンジンの起動状態を確認します。失敗時に別のエンジンで読み直すことはありません。

Markdown 除去と 400 文字制限を適用し、共通 Hub は、HTTP 待機時間を抑えるため UTF-16 で A.I.VOICE2 は最大84単位、VOICEROID2 は最大28単位ずつに分け、順に合成して再生します。共通 Hub の初代と VOICEVOX にはまとめて渡します。A.I.VOICE2 専用の `aivctl.exe serve`（通常は 17862 番）でも再生できます。専用サーバーの識別は認証付き話者一覧が HTTP 404 を返し、`/speakers` にエンジン指定がない場合に限ります。専用サーバーでは UTF-16 で 28 単位を超える文章を `POST /api/v1/script/split` で分割して順に合成します。「読上げ停止」や次の発話で再生が止まります。処理中の HTTP 要求や合成は完了することがありますが、その音声は破棄されます。WAV を返せない VOICEPEAK 体験版は対象外です。

## Linux 追加 Wayland 環境・IME と画像貼付（`soda-desktop-webview`、`T10.02.wayland-input`）
- **Sway + IBus/Mozc（純 Wayland、`GDK_BACKEND=wayland`, `GTK_IM_MODULE=ibus`, `DISPLAY` 未設定）**: 実 Sway 1.9 headless 上で `soda-desktop-webview` を起動し、IBus/Mozc のローマ字→漢字変換（`nihon ` → `日本` → `Return` 確定）において preedit 中は PTY へ漏洩せず、確定時に DOM `compositionend`（`日本`）が 1 回だけ発火して `a日本` が単一ペイン・単一 `run_id` へ送信されること、および実 Wayland クリップボード（`wl-copy`）からの PNG 貼付・保存・PTY パス送信・通常閉鎖後のペイン継続を検証済みです（`scripts/smoke_desktop_webview_wayland_input.py`）。
- **非 Sway Wayland コンポジタ（`labwc 0.7.1` headless、`zwlr_data_control_manager_v1`・単一座席 `seat0`）**: `sodashitsu-tui::clipboard::single_wayland_seat` が実 `wayland-info` の右寄せ `%2u` global ID（`name:  9`）を空白トリムして受理するよう修正し、非 Sway 環境でも `soda-desktop-webview` の通常起動・ログイン・キー入力・Wayland PNG 画像貼付・通常閉鎖後のペイン継続を検証済みです。macOS（`T10.02.macos`）は別範囲です。
