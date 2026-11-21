# 仕様 · Webプレビューの手動ヘルパー

## 操作

Vue端末の既存の「Webプレビュー」で、現在のペインの表示を許可する。画面は表示先IDと「ヘルパー未接続」「ヘルパー接続中」のどちらかを表示する。現在の許可の登録および30秒ごとの定期更新の応答で状態を更新する。画面のラベルは直近の応答時点の状態を表す。許可の取消や画面を閉じる操作は、既存の許可と一緒にヘルパーを解除する。直ちに期限更新をやめ、次の表示先を開くときは以前の応答を捨てる。

ブラウザーPCで `sodactl preview helper --url URL --viewer UUID [--machine UUID] [--ca-file PATH]` を実行する。既存の `SODA_SESSION` と管理接続の証明書検査を使う。`--url` はAの操舵室のルートURL、`--machine` はAの通常ログインで選べる現在の登録機器のUUID。CLIは固定のWS routeを管理クライアントから組み立てる。設定や資格をペインと共有する必要はなく、ブラウザーと別の現行通常セッションでも指定できる。

登録の成功は1行のJSON `{"status":"helper_ready","helper_id":UUID,"viewer_id":UUID,"target":{"workspace_id":UUID,"pane_id":UUID,"run_id":UUID},"origin":ORIGIN}`。その後は同じWSで10秒ごとに更新し、取り消された資格や閉じた接続を再試行せず終了する。SIGINT/SIGTERMでは接続を閉じて終了する。初回登録と動作中の終了は次のとおり。再試行時は新しいCLIを利用者が開く。

| 状態 | stdout | stderrと終了コード |
| --- | --- | --- |
| 初回の成功前に拒否、応答喪失、時間切れ | 空 | 既存CLIのエラーJSON。通信・業務上の拒否は1、未認証は3、不正な引数は2 |
| `helper_ready` の出力後、更新拒否または接続喪失 | 出力済みの成功行1件 | 既存CLIのエラーJSON。通信・業務上の拒否は1、未認証は3 |
| 利用者のシグナルで終了 | シグナル前に出力した成功行があれば1件 | 空、0 |

管理以外の接続を起こす処理は後続の範囲。固定版の `helper/work/helperGone` と既存CLIの管理WSを使う。[調査の A2・A3](research.md#実装と検証のアンカー)

## WS の型と状態

- `preview_helper_attach` は `{ "viewer_id": UUID }` を受け付け、成功は `{ "helper_id": UUID, "viewer_id": UUID, "target": TARGET, "origin": ORIGIN }`。`TARGET` は現行の3個のUUID。同じWSが現在の同じviewerを再指定した場合は同じIDを返して延長する。同じWSが現在の別の空き枠へ明示的に変更した場合だけ古い枠を解放する。要求に他の欄は受け付けない。
- `preview_helper_renew` は `{ "viewer_id": UUID, "helper_id": UUID }` を受け付け、成功は `{ "helper_id": UUID, "viewer_id": UUID }`。古いIDや別WS由来のIDの更新で登録や切替は発生しない。wsの `preview_watch` の成功に、同じ表示先についての `helper_connected: bool` を含め、表示元WSの同じ画面だけに返す。
- 生きた表示先とそのrunに一つの枠がある。表示先とヘルパーはそれぞれの元WSを持つ。現在の空き枠への登録で新しいUUID。各表示先に一つだけ保持するため、最大32。33番目の表示先は `preview_watch` が `capacity` で拒否する。32件が使用中に既存の表示先の別WSから接続を試すと `preview_busy`。元WSごとに1件。登録または更新から30秒未満で有効。期限の等号は失効。元の表示許可の期限、現在run、元WS、Bの現在のActorのいずれかが先に切れればそちらに従う。枠と期限はインメモリと単調時計で管理する。
- 認証の欠落は既存WSで拒否する。未知・期限切れ・別所有のID・Originが得られない表示先は `preview_not_found`、すでに別WSが接続済みなら `preview_busy`、現在runの交代は `preview_changed`、不正なJSON・UUID・追加欄は `invalid_request`。成功は元の対象と資格が物理送信時にも有効な場合だけ送る。確定した処理が送信中に失効したら元の接続を閉じ、登録や変更を再実行しない。

## Originと機器の取り扱い

通常WSは実upgradeの単一 `Origin` ヘッダーを、現在の管理許可リストに一致した場合だけ表示許可へ保持する。OriginのないWSは既存の表示許可を登録できるが、ヘルパーが接続できる表示先にはならない。AからBへはAで同じupgradeの許可リストを引いた値をB専用WSの内部ヘッダーに設定する。公開入口の同名ヘッダーは信頼しない。Bでは実TerminalClient・`ChannelKind::Ws`・固定パス・有界の単一ヘッダー構文を確認し、HTTPヘッダーから消して内部型として渡す。Aの通常ネットワーク入口では許可された `Origin` から中継ヘッダーを新しく組み立てる。BのUnix接続では実SSHで同じBユーザーとして起動された中継を信頼する。Bでは同じ選択機器の現在の物理SSH上にある表示元とヘルパーのTerminalClient Actorを照合する。Aの通常ログインが別の場合、`runtime/machines/scope.rs` の `open` のセッション単位のrealmは別々になり、同じ物理SSHに属する両realmを確認する。別の物理接続のTerminalClientは表示先IDを知っていても登録・更新できない。同じBユーザーとして内部中継自体を起動できるOS管理者によるブラウザーの識別は、このHTTP Originが提供する証明の範囲外。B内部のHostやCLIのOriginにかかわらず、画面を許可したWSのOriginを返す。ヘルパーの処理はOriginを外部接続先として解決しない。[調査の A1](research.md#実装と検証のアンカー)

## 受け入れ基準と検証入口

- AC1 · 実Chromiumのupgradeを観測し、別々の通常ログインで画面と配布CLIを組み合わせて表示先ID・現行run・Originを確認する。未認証、別機器、旧ID、任意Originを含むJSON、公開入口への内部ヘッダー、二重接続と別WSからの更新を試し、元枠を保持する。画面の初期表示が「ヘルパー未接続」、CLI接続後に実Chromiumの時計を30秒進めると「ヘルパー接続中」、CLI終了後の次の更新で「ヘルパー未接続」と確認する。接続したまま表示許可を閉じた場合も接続資格が失効する。[A1・A2・A3](research.md#実装と検証のアンカー)
- AC2 · 登録・更新は同じヘルパーIDを返す。時計を制御して30秒の直前と等号、表示先32件に異なる32本から接続し、33番目の表示先は `capacity`、別WSが使用中の既存表示先を取ると `preview_busy` と確認する。期限切れの枠は再利用できる。実WSの双方の終了、ブラウザー側のログアウトで認証を消して保存を止めた間、許可取消、ペインstop/restartでも旧資格を拒否し、別画面を維持する。保存中の失効と送出前の競合は、実送信を止めてから状態を変えて観察する。[A2](research.md#実装と検証のアンカー)
- AC3 · 実OpenSSHのBで、Aの実Chromiumが送ったOriginをブラウザーPCのCLIが受け取る。接続中のAとBの資格を比較する。ブラウザーとCLIはAに別々に通常ログインし、同じ登録機器の現在の物理SSHから接続する。別の物理Unix peerから接続したTerminalClientが内部Originを提示しても、元のpeerの表示先への接続は拒否される。Bで登録が確定した後、元WSへの物理mux送出の停止点で実SSHを切断して、登録成功を受けずに接続が終わることを試す。新しいscopeでは旧IDを更新・接続できず、新しい表示先IDに新しいヘルパーID。AのIDは維持し、両監視アプリの受付は0件。[A1・A2・A3](research.md#実装と検証のアンカー)
