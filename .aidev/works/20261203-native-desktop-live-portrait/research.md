# 調査 — 作業状態と連動するネイティブ立ち絵

## 調査の問い

- Q1. 静的入口と素材を保ったまま、通常ログインと同じインストールの専用担当だけをどう観測できるか。
- Q2. 既存の状態が何を保証するか。担当交代、切断、失効、遅延応答をどこで区別できるか。
- Q3. GTK の浮遊・移動・描画・フォーカスの API と、既存 UI の操作規範は何か。
- Q4. 専用会話の明示起動、閉鎖と回収、通常設定の再利用の起点はどこか。

## 判明した事実

### 入口、本人性、状態の意味

- F1. `portrait` は Linux の同一バイナリから起動する独立 GTK 窓で、無認証・オフラインで動く。同梱素材は女性船長（既定）、男性船長、ロボット船長、アイコンの4点。素材ごとの crop と縦横比を保ち、長辺64〜512（既定192）に変換する。終了は閉じるボタンまたは WM の閉鎖から destroy → main quit。現行入口に接続設定、アニメーション、移動の独自操作、Escape 処理はない。（`crates/desktop-assistant/src/main.rs:31,141`、`crates/desktop-assistant/src/linux/portrait_window.rs:16,48,76,91`）
- F2. 専用会話は `conversation [--url …]`。3個の対象 UUID をすべて指定した閲覧モードとは入口の条件が異なり、専用会話はローカルの `Store::device_id()` を使う。接続先は明示 URL が優先、未指定時は設定の保存値。認証は `SODA_SESSION`。数値 HTTP ループバックとポートを検証し、通常の管理 WS を cookie で開く。インストール UUID は認証情報とは別である。サーバーは接続元のループバックと通常管理セッションの両方を要求し、`device_id` に一致する永続専用 binding だけを選ぶ。（`crates/desktop-assistant/src/main.rs:33,39`、`crates/desktop-assistant/src/linux/conversation_window.rs:15,55,208`、`crates/desktop-assistant/src/preferences.rs:118`、`crates/management-client/src/loopback.rs:167,184,244,317`、`crates/server/src/runtime/http.rs:1012`、`crates/server/src/runtime/desktop_conversation.rs:190`、`crates/server/src/runtime/panes/desktop_conversation.rs:251`）
- F3. `desktop_conversation_get` は正規の非 nil UUID 1個を受け、boot ID・状態・任意の binding・利用可能 engine・任意の operation ticket を返す。binding に binding revision、workspace、tab、pane、run、任意の agent ID がある。現在状態の評価では run と binding を再確認してから認証 grant 下で公開する。対象なし・開始中・観測中・停止中・停止済み・対象変更・不明は別値である。サーバーは実端末の観測に2秒の期限を設け、確認した担当の `ScreenIdle` のみ `Ready` にし、担当を確認できた場合のその他の evidence は `Unavailable` に集約する。下層では `ScreenWorking`、`ScreenBlocked`、`None` を区別できるが、現在の応答には個別の evidence がない。観測 conflict は `Changed`、その他の観測失敗は元の `Observing` を保つ。最終照合で run/binding が変わった場合は WS の `run_changed` エラーになる。（`crates/protocol/src/desktop_conversation.rs:10,39,125,139,157`、`crates/server/src/runtime/panes/desktop_conversation.rs:251,267`、`crates/server/src/runtime/desktop_conversation.rs:201,439`、`crates/server/src/runtime/ws.rs:1091,2017`、`crates/agent-observation/src/model.rs:40`）
- F4. get のみで担当の起動・送信・停止やクライアントでの会話本文取得は発生しない。get 自体はサーバーの既存端末観測を使い、対象状態によってはメモリ内の有界な操作 ticket を確保・再利用する。ticket は60秒・最大64件。クライアントが `operation_id` を使わなくても、この既存の副作用はある。ticket の枯渇と担当状態を同一視しない。（`crates/server/src/runtime/desktop_conversation.rs:21,65,74,201,266,439`、`crates/server/src/runtime/ws.rs:2017`）
- F5. 専用会話の `actions::follow` は stop と受け手終了を監視して次の接続前に current/stamp を空にし、接続ごとの世代を更新する。現在状態の WS 要求は一件ずつ、成功後の次回は1秒後。歓迎フレームと応答 ID を検証し、送信3秒・応答8秒、深さ8・ノード1024・専用プロトコル8 KiBの JSON 限度を持つ。汎用 WS 自体には別のメッセージ・フレーム上限があり、`state_changed` は本文 JSON の展開前にヘッダーで振り分ける。明示コマンドがなくても binding/agent を観測すると本文 reader を生成し、別 WS で source watch と本文ページ取得を始める。立ち絵に再利用できるのは `Loopback`、WS の welcome/応答・エラー解釈と current 型までで、既存 `follow` の単純呼び出しは本文禁止の受入条件を満たさない。（`crates/desktop-assistant/src/conversation/actions.rs:19,128,204,255,344,384,411`、`crates/desktop-assistant/src/conversation.rs:189,282,339`、`crates/management-client/src/loopback.rs:184,293`）
- F6. WS の認証拒否は HTTP 401/403、RPC の `authentication_required` として現れ得る。切断や socket EOF はそれだけで失効と断定できない。既存 WS サーバーは認証許可が失効すると処理を終えるため、失効で接続が閉じた場合も、再接続時に拒否を確認できる。専用会話の coordinator は拒否を表示して監視を終え、失敗した transport は再接続する。現在のセッション値を再起動せずに受け渡す入口は、調べた `main.rs` と専用会話入口では見つからなかった。（`crates/management-client/src/loopback.rs:269`、`crates/server/src/runtime/ws.rs:1091,1227`、`crates/desktop-assistant/src/conversation/actions.rs:140,172,287`、`crates/desktop-assistant/src/main.rs:33`）

### UI とネイティブ API

固定参照は root が直読した TS `176b20258b2082fa92b70abebc07e08e3023caef` と依存コードを用いた。ファイルと確認範囲は [一次資料の索引](evidence/research-primary-sources.json)。

- F7. TS `packages/desktop-assistant/src/controller.ts` の `render` は enabled/mode を見て `characterBounds` で表示位置を決定する。`src/main.ts:390` の `characterState` は音声 speaking、セッション agent の working、idle の順で状態を選び、reducedMotion/followSystemMotion/idleFloating/iconRotation/paused を扱う。`src/main.ts:416` の `localWindow` は立ち絵を frameless・透明・focusable false・skipTaskbar とし、前面レイヤーと `showInactive` を使う。`src/geometry.ts` の `characterBounds` は選択ディスプレイの work area 内に縦横比、寸法、位置を収める。`assets/character.js` は単調 revision、hidden/reduce/paused でキャンセルとリセット、working/speaking/notification での拡縮・浮遊、クリックで会話を開く操作、pagehide での回収を持つ。
- F8. ロック済み GTK/GDK 0.18.2 では、GTK `auto/window.rs:605` の `begin_move_drag` がボタン、ルート座標、イベント時刻を WM に渡す。同 `:1090,1168,1265` に `set_accept_focus`、`set_focus_on_map`、`set_keep_above` がある。鍵操作経路を必要とする場合、マップ時の focus 制御と通常の focus 可否は別の設定である。`widget.rs:13,160` の `add_tick_callback` は frame clock と `ControlFlow` を用い、返す `TickCallbackId` は `remove(self)` による明示解除を持つ。ID の Drop による自動解除はない。GTK `auto/settings.rs:261,1132` に `gtk-enable-animations` の値取得と変更通知、GDK `auto/screen.rs:74` に `is_composited` がある。rootはさらにGDK `auto/monitor.rs:103,338` の `workarea` と `connect_workarea_notify`、`auto/screen.rs:132,154` のmonitors/size変更、`auto/display.rs:122,134` のpoint/windowからのmonitor選択を直読した。API の存在と、実際に WM が表示・座標・focus 要求をどう扱うかは別の検証対象である。（[一次資料の索引](evidence/research-primary-sources.json)、`Cargo.lock:820,1292`）

| UI の既存パターン | 開く操作 | 確定・取消／閉じる | キーボードと focus |
|---|---|---|---|
| Rust GTK 専用会話 | 明示した `conversation`。編集は「本文を編集」 | 送信・編集を取り消すを分離。停止は別確認で既定がキャンセル。閉じると監視だけ終了 | Ctrl+Enter で送信、Escape で窓を閉じる。編集と確認の終了で元の操作へ focus を戻し、送信後も明示操作と同一 target・active 窓の条件でのみ復帰。（`linux/conversation_window.rs:55,365,415,437,458,501,536,548,646,731`） |
| Rust GTK 設定 | 明示した `settings`。標準 Entry/Button | 保存が確定。再読込みで保存値を反映し、閉じる操作自体から保存は発生しない。受理済み保存は閉鎖後も worker が完了を待つ | 標準ウィジェットの移動・活性化に任せる。独自 Escape や background からの focus 移動の処理は確認範囲にない。（`linux/settings_window.rs:30,72,139,167,186,206,223`） |
| Rust 静的立ち絵 | 明示した `portrait`、GTK の通常窓 | 設定の確定操作なし。閉じるボタンまたは WM 閉鎖で表示終了 | 標準ボタンに加え独自のキー・focus 抑制は持たない。（`linux/portrait_window.rs:91,108`） |
| 固定 TS 立ち絵 | 設定された enabled/mode で表示。立ち絵クリックが会話を開く明示操作 | enabled/mode を描画へ反映し、hidden/paused/reduce または pagehide で描画を停止・回収。調査した立ち絵範囲からネイティブ移動の確定・取消は確認できなかった | 立ち絵は focusable false と `showInactive`。立ち絵自身でのキーボード完結の規範は確認範囲にない。（F7） |

表の Rust パスは `crates/desktop-assistant/src/` 基準。TS の初期非活性表示と明示的な会話起動は AC-I4 に対応する。キー操作も必要な Rust live 窓には、GTK の専用会話・設定にある明示操作と標準コントロールの規範を適用する余地がある。TS の focusable false をそのまま全操作に適用すると、AC-I3 の移動・動きの変更・閉鎖を同じ窓で完結できない。

### 終了、補助子、ローカル設定

- F9. `linux::Worker` は current-thread Tokio runtime を別の名前付きスレッドで実行し、`stop(self)` が oneshot を送って join する。専用会話は GTK destroy で GLib watcher を abort して main quit し、その後 worker を停止する。既存 `stop` は強制終了ではないため、新しい async 処理は接続・受信・待機に停止を伝える必要がある。通知の `Launcher` は既存の別バイナリ WebView を argv で起動し、`wait_check_async` と弱参照で異常終了を表示する。そこでは意図的に `SODA_SESSION` を消す。専用会話は同じ assistant バイナリで明示 `conversation --url …` と通常セッションが必要で、通知ランチャーをそのまま転用できない。通知で使う pending は事前照合用であり、起動した子の存続中に新しい子を防ぐ仕組みではない。（`crates/desktop-assistant/src/main.rs:88,191,242,293`、`crates/desktop-assistant/src/linux/conversation_window.rs:55,208,731`）
- F10. `preferences::Store` は絶対 `XDG_CONFIG_HOME` または絶対 `HOME/.config` の `sodashitsu` 配下を使う。接続先 `desktop.json` v1 とインストール UUID `desktop-device.json` v1 は別。厳密型、上限・private file・stable read・lease・atomic commit を使い、不正 UUID の置換は行わない。接続先の保存は読み取った値を最終比較し、競合・書き込み後の cleanup 不明を報告する。live 立ち絵の位置や動きは既存2文書の schema にない。保存を追加する場合はこの所有・期限・衝突処理を参照できる。（`crates/desktop-assistant/src/preferences.rs:18,51,88,118,156,192,229,248`、`crates/desktop-assistant/src/linux/settings_window.rs:72`）

## 影響範囲

- Linux assistant の CLI 入口、GTK 立ち絵、専用 current を読む接続と GTK の watch。静的コードの素材読み込みと通常起動を維持する。（F1、F2、F5）
- 専用会話への明示起動、子の重複防止・終了通知、位置や動きの設定を保存する場合の private store。サーバー側は現行 get で区別できる状態が境界で、専用担当の作成・送信・停止や transcript reader は立ち絵の依存に含める必要がない。（F3〜F5、F9、F10）
- 隔離 X11 の静的描画 smoke は4素材の寸法・アルファ・画素と個別終了を確認している。専用会話の Linux smoke は実サーバーと実 PTY、2つの config、通常 pane、WS の応答保持、AT-SPI と実キー入力を利用する。組み合わせて live 立ち絵の対象分離と負観測の起点にできる。（`scripts/smoke_desktop_portrait.py:61,93`、`scripts/smoke_desktop_conversation_actions.py:160,187,425,471,499`）

## 実現性とリスク

- 現行 get だけで「入力できます」「入力不可（作業中・確認待ちなど）」「未確認」の表示を構成できる。作業中の断定や承認待ちとの識別を求めるなら現行 get の情報だけでは不足する。Unavailable に活動的な描画を割り当てる場合は、ラベルと描画の意味を入力不可に揃える。（F3）
- 監視では get 1件を直列に実行し、結果の適用前に接続世代を確認できる。接続断・認証不可・対象変更で旧表示と旧操作の手掛かりを失効させる。WS の異常切断から認証が再確認されるまでに時間差が生じ得る。認証の欠如を常時再試行すると無駄な接続になる。（F5、F6）
- GTK を使って非活性表示、明示的な操作、WM drag、描画の制御を組み立てられる。位置変更とドラッグを WM に委ねる場合、キーボードの確定・取消を同じ手順で保証できるかは未検証。対象モニターのwork area取得・変更通知はF8のAPIで特定した。実WMでの再クランプは未検証。透明化の fallback と X11 の描画・focus・WM・サイズ変化は実機相当の確認が必要。対象外の Wayland 動作はここから推定できない。既存 Xvfb のみの smoke で WM 移動、透明合成、非活性表示を合格にできない。root の隔離 probe では private 展開した Openbox 3.6.1-12build5 と xcompmgr 1.1.8-1 を使い、実在する `_NET_SUPPORTING_WM_CHECK`、`GdkScreen.is_composited = true`、RGBA visual を確認した。製品バイナリの挙動は別途確認する。（F7、F8、[rootの隔離probe](evidence/research-wm-probe.json)）
- 一つの会話窓を立ち絵から開いたまま立ち絵だけを閉じる条件では、会話窓の寿命と立ち絵所有の起動補助を区別する必要がある。閉じた後に再度立ち絵を起動しても既存会話窓を再利用する要件とするか、子数の上限単位をどこにするかは design に残る。既存アプリにその単一インスタンス機構は未特定。（F9、`requirements.md` AC4/AC5）

## 実装アンカー

| ID | 位置 | 起点 |
|---|---|---|
| A1 | `crates/desktop-assistant/src/main.rs:31,33,39,88,141` | CLI help/dispatch、認証と接続先、worker の起動と join |
| A2 | `crates/desktop-assistant/src/linux/portrait_window.rs:16,48,76,91` | 素材表、静的 option、crop/scale、独立 GTK 窓 |
| A3 | `crates/desktop-assistant/src/conversation/actions.rs:128,204,255,309,344,384` | current 監視と request ID、認証失敗と別 reader の結合点 |
| A4 | `crates/protocol/src/desktop_conversation.rs:39,125,139,157`、`crates/server/src/runtime/desktop_conversation.rs:190,201,439` | 専用 current と担当 identity、通常認証、実 PTY 観測 |
| A5 | `crates/desktop-assistant/src/linux/conversation_window.rs:55,208,536,731`、`crates/desktop-assistant/src/main.rs:293` | 既存会話の明示入口と閉鎖、非同期子監視の例 |
| A6 | `crates/desktop-assistant/src/preferences.rs:88,118,156,229` | private 設定、インストール UUID、競合と中途結果 |
| A7 | `scripts/smoke_desktop_portrait.py:61,93`、`scripts/smoke_desktop_conversation_actions.py:425` | GTK 画素、隔離 X11、実 PTY、アクセス可能な実 UI |
| A8 | GTK window/widget/settings と GDK screen（F8） | map と focus、WM drag、tick、システム設定。workarea/monitor変更はF8に追記。専用会話の単一インスタンス機構は未特定（必要性をdesignで決める） |

## 実装時の注意

- `Ready` のみ入力可能と扱う。GET の operation ticket は状態でも UI の action authority でもない。共有可能な WS コードに get 専用の呼び出しを置き、立ち絵の型に Change/Receipt/本文表示を持ち込む必要はない。（F3〜F5）
- セッションを argv・UI・新設ファイルに出さない。専用会話の子には親と同じ確定 URL、構成ディレクトリ、認証環境を渡す経路を検討する。再び設定ファイルから URL を解決すると、起動中の設定変更で立ち絵と会話が別サーバーを指すことがある。（F2、F9、F10）
- 保存する幾何はウィンドウと work area の実サイズで再評価する。浮遊描画が必要な状態でも、ポーリング先・保存座標・入力対象の位置を各フレームで変える理由はない。hidden/unmap、動き抑制、destroy の解除を描画コールバックの所有に含める。（F7、F8）
- Node 版の旧設定・旧 ID の読み替えは要求にない。ここで参照した TS は機能の一次資料として使う。（`AGENTS.md` 最優先方針、`requirements.md` スコープ、F7）

## design への申し送り

- live を選ぶ明示入口、state の表示と描画への対応、起動時に接続先が未設定・資格情報なしの場合の UI を仕様にする。期限・最大 in-flight・再試行・停止と join、旧 target の無効化単位を明記する。
- キー操作での移動の開始・確定・取消、Escape の優先順位、位置と動きの適用範囲・保存規則、非活性で起動した立ち絵への明示フォーカス経路、既存窓の前面化と動き抑制の反映を決める。GTK の API 読解で確定できなかった WM 挙動は隔離 X11 で確認する。
- 子会話窓と起動処理の所有境界を決め、重複防止の単位、成功/失敗表示、閉鎖競合、親の再起動時の扱いを記述する。閉じた後の担当・既存会話・通常端末の存続を実 PTY で確認する。
- get 以外0件、画素と可読状態、focus、切断・認証拒否・遅延・担当交代、2インストールと通常 pane、動き停止・再表示を観測する方法を定める。現在の調査はコード読解で、live の GTK/PTY 動作・リソースの測定は検証工程に残る。
