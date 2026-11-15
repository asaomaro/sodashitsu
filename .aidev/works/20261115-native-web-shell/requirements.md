# 要件: native Vue画面からの日常端末操作

## 背景 / 課題
親T5は3f3d6a2まででcurrent Rust server/実PTY/WS snapshot・差分・ACK・connection/run fenceを完成した。現在Rust版にはVue画面がなくbrowserから日常利用できない。親T6はUI surfaceが広いため、最初にログイン→workspace→実端末操作→再接続の独立した利用導線を成立させる。charterなし。userは全親taskをfull/autonomousで継続、互換/移行code不要、task local commits/最後だけpushを指示している。

## 目的 / ゴール
新規利用者がRust serverのURLをbrowserで開いてログインし、workspaceの作成/選択から実shell出力を読み入力できる状態。接続切断/再接続/resize/終了/通常再起動の状態が画面で分かり、古い接続や端末への誤入力を防いで作業を続けられる状態。

## ユーザーストーリー
- US1: 利用者として、URLを開き現在のtokenでログインして作業場所を選びたい。コマンドによるHTTP手操作なしに使いたいから。（AC1, AC2, AC-I1〜AC-I4）
- US2: 利用者として、色/履歴/代替画面を含む端末を読み、文字・日本語・テキストpaste/基本キーを送信したい。shell/agentと日常対話するため。（AC2, AC3, AC-I3〜AC-I5）
- US3: 利用者として、切断/失効/停止・新runを識別して現在状態から再開したい。古いキーを別processへ送らず安全に継続するため。（AC3, AC4）

## スコープ
### 対象
Vueのcurrent client/基本画面とRustからの配信。ログイン/ログアウト、workspace一覧/新規作成/選択/削除、pane表示/起動/停止、current terminalの確定snapshot・差分表示/ACK、連続出力/履歴/色/リンク/alt/cursor/input modes、キー/日本語IME/テキストpaste/選択copy、resize/再接続、最小の狭幅表示、browser E2E/新規利用手順。既存Vueの機能/操作感は固定sourceで調べ、必要なUI資産を利用できるが旧APIと一時adapterは持たない。

### 対象外
画像/ファイルのpaste-uploadと表示、ask/display/設定全体/複雑なレイアウト/グラフ/remote desktop等の個別service画面は親T6/T8の後続feature workで実装・受入する。これらを失念して親T6全体完了にしない。本leafではstub route/ダミー成功や旧wire fallbackを作らない。native desktop/TUI、OS実機/正式性能は後続。初回Node引継ぎや旧設定readerは追加しない。

## 機能要件
- F1: URLから実利用でき、未ログイン/失効はログイン画面へ戻る。token/secretをURL・localStorage・consoleへ残さずcurrent Cookieの同一origin契約を使う。TLS/Host-Originの境界を保つ。
- F2: 現在のUUID/runを取得し、workspace/paneの作成/選択/停止/新run起動/削除・状態を表示する。保存の失敗/容量/終了不明を成功にしない。削除などの取り消し可能な確認UIを設ける。
- F3: native確定描画を欠落/二重反映なく表示し、transactionを原子的に適用してからACKする。native parserはserverだけ。画面差分や色/幅を旧xterm quirksへ合わせるserver codeは作らない。
- F4: キーボード/IME/テキストclipboard/選択copyとresizeを操作できる。composition途中の文字やbrowser shortcutを二重送信せず、切断中/古いrunでは送らない。run/connectionを取り直して購読し、未受理入力を自動再送しない。
- F5: 実browserで見た目/DOM/キー/フォーカス/実PTY結果を観測して検証。正常/異常状態・権限・limit・同一session複数tab・reconnectを確認。Rust配信/組込みassetsの実起動も確認。

## 非機能要件 / 制約
Vue維持。Nodeはfrontendのbuild/test toolと通常JS拡張のみに使用し、製品backendはRust。元repo/frozen source/稼働環境/実state/credentialsは変更せず、隔離port/state/fixture browserで検証する。current contractへproducerとconsumerを直接更新する。実装は数十file以内のslice、root実装/一次照合、重要taskcheck/cross/fresh final/local task commits、途中pushなし。UIの規範/現行render APIをresearchしてからdesignを確定する。

## 完了条件 (受け入れ基準)
- [x] AC1: release Rust server URLからVue画面を開き、current token login/session復帰/logout・失効を実browserで確認。画面にNode backendや旧版移行経路を必要としない。
- [x] AC2: 実workspace/paneの作成/選択/削除、停止/明示start新run、通常server restart後の同UUID/not_runningを画面操作と保存結果で確認する。
- [x] AC3: 実PTYの手製Unicode/SGR/履歴/alt/cursor/input modes、連続snapshot/差分/ACK、キー/IME/テキストpaste/copy/resizeの結果をbrowser DOM/画面と実process側の両方で確認する。
- [x] AC4: 切断→新connectionで再接続snapshot、旧入力不再送、失効/不正shape/容量/failed/exitを明示し、別tab/clientのPTYや有効接続を壊さない。
- [x] AC5: scoped/static/必要な正負対照/browser E2E/release+committed外部smoke/独立review/docs/local commitを記録。画像等の未受入featureを親計画に残しT6全体完了を主張しない。

## 相互作用の受け入れ基準
- [x] AC-I1: ログインは送信ボタン/Enter、新規workspaceと削除確認は専用ボタンで開く。閉じる/取り消し/Escapeは未送信入力を確定せず元画面へ戻る。処理中のaccepted操作は成功/失敗を観測する。
- [x] AC-I2: 作成/削除/停止/startは明示操作で確定し、取り消しではserver状態を変更しない。切断/失効中は送信できず失敗理由が分かる。
- [x] AC-I3: Tab/Shift+Tab/Enter/Escape等でログイン→workspace選択→作成/取消→端末へフォーカスを移す操作が完結し、scrollback/テキストcopy/pasteの操作を妨げない。
- [x] AC-I4: ダイアログを開くと適切な入力/安全な操作へfocusし、閉じると起点へ戻る。ログイン後とworkspace選択後は選択した端末へ移る。削除後は残った選択対象か新規作成操作へ移る。
- [x] AC-I5: UIの入力/ダイアログのキーをPTYへ漏らさず、端末にfocusがある時だけ端末入力を送る。IME composition、browser shortcut、scrollback選択/copyを保持し、狭幅でも操作が隠れない。

## 未確定事項 / 調査へ送る事項
current semantic rowsのVue renderer/選択・IME・input-mode対応、既存UI資産の再利用範囲、frontend package/build/配信/埋込み、CSP/asset path、WAI-ARIAや既存terminalの相互作用、browser実観測の道具。rootが現物/一次資料を確認してresearch/designで確定する。人間判断が必要な事案は現時点なし。
