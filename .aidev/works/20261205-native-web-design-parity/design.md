# 仕様：既存 Vue のブラウザ操作を Rust 版へ接続する

## 概要

既存 Vue の画面、スタイル、表示状態、キー・フォーカス・ドラッグ制御を取り込み、Rust の現行 API、ドメイン、保存、認証、PTY を使って実動作させる。通常ログインから実端末の入力・再接続までを先に結び、その上で既存の利用経路を順に切り替える。切替済みの経路から同じ責務を持つ再構成側の画面と制御を取り除く。

## 設計方針

- 採用元と画像比較基準を `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef` に揃える。稼働 TS の `27d6075` は祖先であり、稼働 TS の実環境と未コミット差分は読み取り・比較・移植の対象外とする。別 HEAD の機能差分は根拠と対象を別に記録する。判断の経緯は [decisions.md](decisions.md) の D4–D6 に従う。
- 採用単位は [frontend-audit.md](../../../docs/migration/frontend-audit.md) の20利用単位。取り込む元パス・シンボル、対応する native ソース、接続変更、互換処理の除去、継承する試験を各利用単位から辿れるようにする。比較と採否の記録先は同監査表とし、実測後に未検証範囲を更新する。
- Vue はブラウザ用にビルドして Rust サーバーから配布する。フロントのビルド時に Node を使う。製品起動時の Web 提供と API は Rust で完結させ、既存の Node 拡張実行と Python 音声の方針を維持する。
- 現行の新規利用前提を継承する。採用コードに含まれる旧設定キーの移送、`NativeTabView.vue::migrate` の旧共有 tab 移行、旧保存・認証形式の読込み、旧 wire への fallback を除去する。現行の設定初期化・保存・復元は Rust の契約を使う。

## 対象範囲と依拠する既存の事実

以降の「既存 Vue」は固定 TS の `packages/web/src/`、「現行 Web」は Rust リポジトリの `web/src/` を指す。根拠の詳細と検証限界は [primary-notes.md](primary-notes.md)、[research.md](research.md)、監査表を参照する。

|対象|依拠する実装と取り込む責務|
|---|---|
|ブラウザ入口|既存 `App.vue::template`、`screens/screens.ts::SCREENS`、`SettingsDialog.vue` の画面構成・導線、`theme/ThemeController.ts::start/apply/applyUiStyle` と `styles/uiStyle.css` のテーマ適用・様式。現行 `App.vue`／`WorkspaceSession.vue` の個別ダイアログ構成とは表示単位が異なる。|
|操作と表示状態|既存 `Sidebar.vue`、`store/sidebarTree.ts`、client-core `workspaceGrouping/sidebarLayout`、`TabBar.vue::onTabPointer*`、`ActionDispatcher.ts::movePaneToTab/movePaneToEdge` が表示・並び・D&D・操作後の選択を担う。`MobileShell.vue`、`ExtraKeys.vue`、`useVisualViewport.ts` がモバイルでの pane 選択・入力・寸法を担う。|
|通信と認証|既存 client-core `net/Connection.ts::login/request/handleMessage` は旧 `/api/login`、`/api/session`、`/ws` と型付き操作・通知・端末 sink を使う。現行 `client.ts::Client::login/http/connect/request` と `protocol.ts` は `/api/v1/login`、`/api/v1/session`、`/api/v1/ws`、現行の要求とイベントを使う。|
|画面と端末の境界|既存 `StoreAdapter.ts::applySnapshot` は画面へ snapshot を反映する。`TerminalRegistry.ts`／`useTerminalSurface.ts` と `TerminalPane.vue` は端末表示先のライフサイクル・入力・フォーカスに関わる。現行 `terminal.ts` と `TerminalPane.vue` は Rust の `terminal_begin`／`rows`／`commit` に従う描画経路を持つ。|
|機能別制御|既存の会話・履歴・質問・通知・拡張・表示面・ファイル/Git・接続・リモート画面のアンカーと現行 Web の照合は監査表の各行に従う。サーバー API 追加は、その利用操作に必要な現行契約の不足箇所に限る。|

限定単体6ファイル172件は既存制御の検証例。source alias を使った Vite ビルドと、セッション未認証時に実 App のログイン画面をデスクトップ・モバイルで表示できるところまで確認した。型検査、認証成功後の現行 API 接続、画素の一致は実装後に検証する。ビルドと限定単体の詳細は [test-result.md](test-result.md) を参照する。

## インターフェースと状態の所有

```mermaid
flowchart LR
    UI[既存 Vue の shell・画面・操作] --> Actions[ActionDispatcher と各画面の制御]
    Actions --> Client[現行 Client と操作ごとの型変換]
    Client <-->|現行 API| Rust[Rust 認証・ドメイン・保存・PTY]
    Client --> Store[StoreAdapter と既存の画面用 store]
    Store --> UI
    Client --> Frame[現行の端末フレーム確定と描画]
    Frame --> Host[既存 Vue の端末表示先]
    Host -->|所有を確認した入力とリサイズ| Client
```

### 接続と要求

|既存の境界|現行 Client への接続|
|---|---|
|`ConnectionPort` の `login/logout/connect`、型付き `request<M>`、`sendInput`、必要な `createAuxiliary`|`Client` のログイン・HTTP・WebSocket・要求管理を使用する。選択した機器のセッションとスコープに要求・入力を結び、補助接続も必要になった操作ごとに現行の権限と接続先を確定する。|
|`StorePort` の `applySnapshot/applyEvent` と接続・認証の通知|`Client` を生成する `Hooks` の `state(Document)` を `StoreAdapter` の画面向け snapshot に投影する。`phase(Phase)` は接続・再認証の表示、`status` は対象 pane の状態、通知系 hook は各画面の購読へつなぐ。既存のイベント取込口は内部の画面更新に使う。|
|`TerminalSinkPort` と既存端末 host|現行 `Hooks.render(snapshot, current)` と `inlineImages` を現行描画に渡す。`current` を含むフレーム有効性を描画完了まで保持する。既存 host は表示先・フォーカス・入力を担当する。|

- 既存 Vue の入口で現行 `Client` を構成する。`Connection::login/request/handleMessage` の呼び出し側が必要とする形を接続し、URL と wire、ログイン結果の受理、要求 ID と応答の対応、接続寿命は現行クライアントに集約する。投影する state・pane status の入力は `Client.state` と `statuses` および対応 hook に揃える。
- `ActionDispatcher` と各画面の controller は既存の操作名、メニュー、確認と選択の振る舞いを使う。実装する操作ごとに、既存の要求引数から現行 API の対象 UUID・要求 ID・必要な版や許可への対応、必要な通知と応答、成功後に表示を更新する契機、失敗区分を決める。現行 API の不足は対象操作を成立させる範囲で補う。旧メソッド全体の変換表や転送サーバーは設けない。
- 認証は `LoginView.vue` の実動作まで接続する。初回縦切りは通常の現行ログインで通し、固定 Vue の OTP/TOTP、失敗理由と制限を含む残りの導線は現行認証の対応と照合する。機能が成立する経路を提供し、未接続の方式は不足として残す。

### ドメインと表示状態

- workspace・tab・pane・group などの識別子、順序、所属、保存された設定と操作結果の正本は Rust。`StoreAdapter::applySnapshot` へ現行 snapshot を画面用に投影し、以後は対応する現行イベントを同じ store に反映する。既存の grouping/sidebar 計算はこの投影を入力とする。代表 repo などの入力項目が現行データに足りないときは取得先を補い、UUID を作り直したり別モデルで構造を上書きしたりしない。
- 選択画面・フォーカス・ドラッグ中の状態・設定の編集中の値は、採用した Vue の store／controller が所有する。現行 API が確定した共有設定だけを `ThemeController` などの適用側へ反映し、起動時のブラウザ側の控えは初回描画のために使う。編集中の値を保存済み扱いしない。
- 接続切替・再接続では機器と接続世代を照合して snapshot とイベントを反映し、古い購読、旧選択、旧入力先を解除する。同一の機器・接続・対象・必要な run に属する結果だけを現在の画面へ反映する。受理済み操作の結果追跡は画面の選択や表示寿命から独立させる。

### 端末

- 既存 `TerminalRegistry` と `useTerminalSurface` の表示先・attach/detach・フォーカスの責務を使い、現行の端末イベントを `terminal.ts` のフレーム検証と描画に渡す。PTY のセル、幅、画像、確定されたフレームは現行経路を正とする。現行 renderer の xterm 向け描画コマンド生成を使い、旧 OUTPUT/SNAPSHOT wire への変換や再復号を挟まず、揃った `begin`／行／`commit` を有効な表示先へ反映する。
- 既存のキー・IME・ポインター・タッチ・リンク・ファイル操作を pane の端末表示先から接続する。現行クライアントとサーバーの入力所有を通し、機器・接続・pane・run・描画状態が合う操作だけを有効にする。画面切替では既存 `visibility:hidden` と `inert` の寸法維持・入力隔離を使い、非表示・未計測の寸法でリサイズを送らない。復帰や mobile viewport の変化では有効な可視寸法を使う。
- 復帰時のフォーカスは起点と現在の選択を照合し、必要な描画確定後に戻す。フォーカス移動済み、閉じたダイアログ、再選択した pane、切替前の接続に由来する完了通知はフォーカスを動かさない。

## 利用経路と切替順

|順序|操作を完結させる範囲|接続と切替で確認すること|
|---|---|---|
|1. ログインして端末を使う|通常認証 → 既存 shell → workspace/tab/pane 選択 → 実 PTY の表示と入力 → 切断・再接続|隔離した現行 Rust へ `/api/v1` で接続し、出力、入力、同じ対象の復帰、所有リセット、旧フレームや入力先の無効化をブラウザで実証する。実証前は現行配布の入口を維持する。|
|2. 作業場所と端末を整理する|残りの認証・機器接続、sidebar の worktree/group、tab/pane の分割・D&D、テーマと各設定、mobile・追加キー・端末周辺|実データの並び・保存、タブ/ペイン移動後の選択、取消と所有、キー・IME・タッチ・非表示時サイズまでつなぐ。WorkspaceOrganization のコミット済みサーバー処理を既存導線から使い、Rust リポジトリで停止中の workspace-organization T2 未コミット差分は別途照合する（上記で除外した稼働 TS の差分とは別）。|
|3. エージェントと仕事を管理する|グラフ、会話・要約・履歴再開、メモ/ToDo、サブエージェント、利用状況/資源、予約|既存画面から実データを読み、許可された編集や再開・予約を確定させる。可視時の購読、表示対象と run の一致、未保存保護、版競合と不明結果を確認する。|
|4. 操作の依頼とツールを使う|質問/成果物、通知/履歴、拡張承認/管理、表示面/アプリ、ファイル/Git、遠隔 Web preview・desktop|各画面から現行の購読・操作・結果照会へ接続する。拡張 digest・待ち、成果物の隔離、表示 frame/ack・permit、ファイルの版、preview offer/期限を検証する。遠隔 desktop は映像・入力・ファイル/clipboard の不足 API を個別に接続する。|
|5. 配布と検証を揃える|各経路の整理、固定基準との比較、コミット済み配布候補の結合検証|残存候補の決定を適用し、参照の無い再構成 UI・制御・試験・配布物を整理する。Rust サーバーから配布したフロントで全切替経路の代表操作を確認し、独立最終レビューを通す。|

初回は採用する source の出所とビルド入口を確定し、そのソースから実接続する。個々の利用経路は、その操作に必要な要求・通知・失敗分類を実装前に特定する。後続経路の全 API の調査完了を初回縦切りの前提に置かない。

### 初回の動作確認

1. Rust が配布する採用 Vue を開き、現行のログインでセッションを確立する。ログインの失敗・期限切れはログイン画面へ反映する。
2. 現行 snapshot 側の workspace/tab/pane を既存 sidebar と shell に表示し、選択した pane の確定フレームを端末表示先で描画する。
3. 同じ pane へ入力し、PTY の応答を次の確定フレームで観測する。別 pane への誤入力がないことを端末の応答で確認する。
4. 接続を切断し、再確立後に現行 snapshot とフレームを受け取る。復帰後に入力できることと、切断前のフレーム・入力先・フォーカス要求が復活しないことを観測する。

### 配布経路の切替

実接続、保護、対象試験、外観が揃った経路から統合候補の通常入口を切り替える。切替予定の経路が揃うまで現行配布の入口で動く機能を保ち、配布候補で置換側の未接続ボタンや架空の値を公開しない。

ビルドと配布の切替では、採用した入口から Rust の静的配布物までを追い、切替前のファイルが旧入口から読み込まれないことも確認する。

## 異常系と切替時の保護

- 送信前失敗・拒否・確定・不明を現行クライアントの契約に沿って表示する。応答を失った操作を自動再送せず、結果照会や再取得で確認する。画面 close とサーバー操作の cancel は区別する。受理済み操作・保存・失効の追跡は、画面を閉じても継続する。
- 危険操作は既存画面の確認と現行サーバーの許可をともに通す。拡張は表示した digest と確認待ちを決定へ渡す。質問は世代と閉じた質問 ID を照合し、成果物が読めない場合や iframe からの確定通知だけで回答を送信しない。通知は既存の重複抑止と現行の共有判断をつなぐ。
- 同じ責務を持つ `WorkspaceOrganization`／`PaneArrangementDialog`／`PaneTransferDialog`、独立の `DisplaySettings`／`ExtensionManager`／`MachineManager`／`AppManager`／`AgentObservation` は、既存導線への切替が通った単位から廃止する。現行 API と操作追跡は採用画面で必要なものを残す。旧入口・import・生成物・試験を辿り、検証内容を採用経路へ継承して重複分を整理する。
- WorkInspection は規約・スキルの参照、RegistrationEditor は拡張登録の編集として利用者判断待ち。既存画面の代替の有無、維持コストと権限の違いは監査表に記録済み。採否が影響するのは2候補だけで、既存経路の実装と検証は進める。

## 検証と画素比較

- 固定 TS の実コンポーネントと Rust 配布候補のブラウザ表示を、同じ表示になる隔離 fixture から作る。fixture は既存参照側と native 側それぞれの通常契約に従って投入する。稼働環境の state・認証情報・PTY は使わない。`scripts/ui-style-compare.mjs` と既存44ショットの条件を比較軸にし、対応する追加画面・状態にも適用する。
- 同一ブラウザと環境でフォントとその読込み完了、DPR、画面寸法、テーマ、classic/modern、画面・選択・展開状態を揃える。caret/アニメーションの停止と時刻等の固定で比較を安定させる。動く PTY 文字など固定不能な箇所は理由・座標・対象を記録し、欠けた部品や未接続機能を隠さない。期待・実測・差分画像を残し、対応する静的領域の差分を 0 px にする。
- 既存のテーマ・viewport・並び・キーなどの単体を継承し、対象 E2E でブラウザの表示、フォーカス、実 PTY の受信入力と寸法、保存結果を観測する。切替の確認には GUI 上の操作を使う。接続、所有、保存に関わる作業を独立点検し、正式な結合確認はコミット済み別 worktree の smoke に揃える。独立最終レビューと、修正した差分の再レビューを記録する。

## 受け入れ基準との対応

- AC1: 固定 TS と Rust のファイル・シンボルを入力に、監査表の20利用単位に差、採否、接続・検証の残り、採用ソースと試験の参照を記録する。
- AC2: 監査表の既存入口と現行 API の実データを使い、ログイン後の端末から各利用経路を順次接続する。要求・通知・操作結果と画面更新を対象試験で確認する。
- AC3: 固定 TS の実画面と同じ表示データの fixture から、同条件の期待・実測・差分画像を作る。動的除外を明記し、対応領域の未解消画素差を残さない。
- AC4: 既存 `SCREENS`、設定、sidebar/tab/pane、mobile、テーマ/様式の状態を基準に、双方のブラウザで代表デスクトップ・モバイルの画面と導線を確認する。
- AC5: 既存操作と現行の接続・所有・サイズ制御を入力に、下記相互作用、再接続、機器切替、非表示と復帰を対象試験で横断する。
- AC6: 監査表の既存画面と WorkInspection／RegistrationEditor の現行ソースを根拠に、価値、既存で代わる機能、維持と権限のコスト、利用者判断を記録する。
- AC7: 切替の実行証拠と依存参照を入力に、同責務の旧入口と不要な配布物・試験を整理する。最終差分と smoke、独立レビュー・修正再レビューの記録で完了を確認する。
- AC-I1: 既存 `App.vue`／`SettingsDialog`／対象ダイアログの入口と閉じ方を基準に、開閉・取消の前後で送信数と保存状態を観測する。
- AC-I2: 既存の設定適用・承認ダイアログと現行 API の拒否・操作結果を用い、確定・即時反映・危険操作に必要な確認と権限、背景入力の隔離を観測する。
- AC-I3: 既存のキー制御、`TabBar`、`MobileShell`／`ExtraKeys` と端末入力経路を使い、IME、D&D、タッチ、追加キー、キーボードだけの画面移動を観測する。
- AC-I4: 既存の画面・端末のフォーカス制御を基準に、開閉と接続・選択変更を行い、遅延応答や旧描画完了が現在のフォーカスを奪わないことを確認する。
- AC-I5: 既存の非表示画面・ダイアログ・モバイルの操作を入力に、背景 PTY の入力が増えず、非表示の間の端末寸法が維持され、可視復帰で有効な寸法を使うことを確認する。

## Architecture 工程への申し送り

採用 Vue の依存先を現行 `Client`・store 投影・端末 host へ移す。接続世代、画面状態、受理済み操作、フレーム確定の所有を複数の利用経路で共有するため、architecture 工程で依存方向と寿命を明確にする。初回の縦切りに必要な境界と検証を先に具体化し、後続各機能の全要求の設計は対応する作業に置く。
