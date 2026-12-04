# 仕様 — Webから端末ペインを別タブへ移す

## 概要

通常Linux Webの端末ツールバーに「別のタブへ移す…」を置く。現行のRust移動処理で候補を取得し、既存／新規タブを選択、閉鎖の影響を確認して一回だけ確定する。移動後は同じpane UUIDとrunを使う。[要件](requirements.md) [調査](research.md)

## 設計方針と対象範囲

- サーバーの変更は通常HTTPへの既存移動ルート登録と、元の画面を照合する読み取り処理。観測には既存pane owner、移動には既存Begin/Prepare/Apply/Verifyを使う。TUIのルーター・要求型と操作経路は維持する。
- Vueの変更は移動用の通信・検証、`WorkspaceSession.vue` の操作とフォーカス制御、専用modal。記録は同じWebセッションのメモリに1件だけ持つ。ページ再読み込みをまたぐ記録の復元は対象外。遠隔machine、同一タブの編集、グラフの移動操作は対象外。
- 検証と説明は通常Linux HTTPの入口、Vueの操作、既存PTYと保存の動作に絞る。既存browser fixture / smokeと利用手順を使う。

## 依拠する既存の事実

- `crates/server/src/runtime/http.rs::router,local_terminal_router,admit,receive_body` と `runtime/transport.rs::connection` で通常HTTPとTUIのルートが異なる。 `runtime/http/pane_transfer.rs::manage` と `runtime/lifecycle.rs::Clients::connection,ConnectionGrant::is_normal_for` が通常認証と接続を照合する。
- `crates/server/src/runtime/panes/pane_arrangement.rs::screen` と `pane_management.rs::observe_terminal_slots` が実際の画面証明を作る。 `crates/domain/src/model.rs::terminal_layout_digest` のRust直列化を使い、通常stateはdigestを持たない。 `crates/protocol/src/local_tui.rs::ArrangementScreen,TransferRequest,TransferReply` が既存wire定義。
- `crates/server/src/runtime/panes/pane_transfer.rs::transfer_inner,transfer_plan` が確定と結果照合を境界付ける。 `crates/domain/src/operations.rs::Edit::MoveTerminalPane` と `panes/topology.rs::apply_transfer` が同じ実体と通常保存を支える。
- `web/src/client.ts::Client.http,localManagementConnection,refreshState,view,refreshGraphPaneStatus,discardInput`、`web/src/components/WorkspaceSession.vue::choose,selectGraphPane,registerView,inputBlocked` が接続、状態、PTY描画と入力を管理する。modalの初期focus、Escape、Tab循環、入力伝播の例は `AgentForkDialog.vue::keyboard,ownsFocus`。外部規範は[一次照合](primary-notes.md)。

## インターフェース / データ構造

| 通常Linux HTTP | 要求 | 成功 |
| --- | --- | --- |
| POST `/api/v1/terminal/move-pane/screen` | JSON `{workspace_id,tab_id,selected_pane_id}`。必須3フィールドのみ、非nilの正規UUID | 200 JSON `{screen,layout,zoomed_pane_id,terminal_ids}`。既存 `ArrangementScreen`、Rust domainの完全な元タブlayout、共有zoom（必須nullable）、昇順の端末UUID集合 |
| POST `/api/v1/terminal/move-pane` | 既存 `TransferRequest` のbegin / prepare / apply / verify | 200 JSON `{status:"ok",result}`。既存のBegun/Prepared/Applied/Verified |

- 両方とも既存のorigin確認、通常session cookie、単一の `soda-connection-id`、`application/json`、メソッド・pathごとのbody制限を通す。screen要求は1 KiB、移動要求は既存128 KiB。Webの成功応答はそれぞれ128 KiB以内で有界デコードする。1 KiBは固定3 UUIDだけの要求に割り当てる。エラーは既存のstatus/閉じた拒否型と整合させる。
- `CaptureTransferScreen` を同じpane ownerに置く。正常grantを入口と観測結果返却前に再確認し、元タブのlayout・zoom・端末集合とslotを同じowner処理で読み、`screen()` に渡す。関係のないタブのslot観測は増やさない。HTTP用の返信はserver内部型で組み立て、protocol crateへdomain型の依存を加えない。
- Webの操作記録は元の選択・画面・WS UUIDとepoch、段階、候補または送出済みplan、最後の結果を持つ。modalの開閉とフォーカス権は同じ記録から独立した寿命を持つ。Begin/Prepare/Apply/Verifyのreplyは未知フィールド、型、id、配列数、順序と重複、必須nullable、digest 32バイトを検証する。Begunは要求画面と現connection UUIDおよび候補所属、Preparedはsource・choice・destination・予約UUIDとAfterの元/先・同pane/run、Appliedはplan.afterの一致、Verifiedは操作種別を検証する。値の比較は構造で行う。

## 振る舞いの詳細

1. **元を読む。** 開く時に `WorkspaceSession` の現選択、layout、共有zoom、端末ID、保存済みfocusと可視端末の既知status・描画を捕捉する。可視の稼働paneは現在のviewに同じrunが描画済みであることを要求し、選択が停止済みならinputをnullとする。状態が未確定のpaneや、通知専用のローカルzoomで共有layoutと実表示が異なる場合は更新を促す。screen返信は捕捉値と構造比較し、同じ接続・選択・画面のまま一致した場合に限り、Rustのdigestを含むscreenをBeginに渡す。
2. **選ぶ。** Begin結果をworkspace名・IDとタブ名・IDで表示する。表示するIDの前方部分が衝突する場合は識別できる長さまで伸ばす。新規タブは各workspaceの固有の選択肢として表示する。同一タブが対象外であることを案内し、サーバーのdisabledの理由を表示する。選択後の「確認へ」でPrepareを送り、サーバーが返した移動元・先、元タブ／元workspaceの閉鎖有無を表示する。「戻る」はplanを破棄する。
3. **確定する。** 確認画面の「移す」で元の投影、接続・選択・画面所有を再確認し、最初のawaitより前に送信をロックする。Applyを一回だけ送る。Begin/Prepareの遅い返信は画面・対象・接続が現行の場合に反映する。送出前の取消と、送出後の画面の「閉じる」を別の状態として扱う。送出後はmodalを閉じても同じ記録で処理中／結果を追う。
4. **確認済みの移動先を描画する。** AppliedまたはAfter照合成功を記録して、通常stateを再読する。元UUIDがAfterのworkspace/tabにあり、稼働していた場合は同じrunであることを確認する。配置変更で端末DOMが交換される場合は既存のview／pane購読更新で移動paneの最新描画を待つ。同UUIDを選択済みというだけで成功扱いのfocusへ進まない。停止paneは入力を有効化せず見出しを使う。操作を開いた同じ選択が維持され、modalを閉じたり別画面へ移ったりしておらず、現時点の描画とfocus所有が一致した場合だけ移動先へfocus。遷移中に変更を観測したら結果の表示まで行い、現選択への自動介入を取りやめる。
5. **フォームと背景を分ける。** `showModal()` と `otherDialogOpen/inputBlocked` を使い、開始時に未送信のPTY入力を破棄する。初期focusはフォーム見出し、確認に入ったら要約または「戻る」。Tabを循環させ、Escapeと目に見える取消／閉じるを用意する。キー・paste・wheel・pointerを背景へ伝えず、変換中のEnter/Escapeを確定・閉鎖として扱わない。取消時はまだ有効な起点、無ければ現在画面の操作要素に戻す。フォームを閉じた後の端末入力には現行の選択・run・描画条件を適用する。

## エラー処理 / 異常系

- 選択変更、切断、元layout/run変更、準備時のworktree相違、保護・上限、grant失効を表示する。送出前の失効はplanを破棄し、現在画面から明示的にやり直す。確定の既存typed拒否（400 invalid_input、401 unauthorized、429 busy、409 その他）で拒否を確定する。
- ApplyをHTTPへ渡した後の切断・期限・不正または不一致の応答・失効した接続からの応答・`outcome_unknown` は結果不明。フォームを再度開けば同じ操作を表示する。同じepochの期限切れ・不正応答でも、再接続した別epochでも、現時点の通常接続で既存plan.afterの `verify` と現状態の読取りを行う。別epochの旧planはApplyに使わず、Verifyと読取りだけを許す。照合は利用者が「結果を確認」で起動する。Afterが一致すれば適用確認を表示する。照合が失敗または不一致なら現在の元／先の所属を表示し、適用有無は不明とする。状態を観測しただけで成功・取消へ変更せず、照合中／結果不明は新しいApplyに使わない。自動適用・再送・再移動は行わない。認証リセットで記録と旧応答の反映権を破棄する。
- 移動結果が既知で、その後のstageで対象やrunが変わった場合は移動結果を維持し、現在の端末復帰に失敗したことを別に示す。

## ドメイン固有の考慮

Rustの正規UUIDと保存経路、既存のworktree同一性、pane付属の保護をそのまま使う。検証の構成は通常HTTPの同一session・接続・入力制限、Webの候補・確定・再接続と遅延、同じrunのPTY入出力と再起動後配置。別worktreeの正式smokeに結合ケースを集め、変更しないTUI・他OS・保存全域の再試験は対象外。既存ownerの読み取りを追加する範囲なので、独立architecture工程は不要。

## 受け入れ基準との対応

- AC1: 現選択からscreen/Beginを呼び、Begunの候補・disabledとPrepareの拒否を表示する。
- AC2: Prepareの元・先とclosesフラグを表示し、確定操作でのみApplyする。After・現在のstate・PTYの描画を照合し、同UUID/runの入出力を確認する。
- AC3: Beginのexisting/new_tabから両経路を通し、既存保存経路を使う。選択・focusの履歴を用い、古い応答による選択やfocusの変更を遮断する。
- AC4: WS welcomeの接続UUID/epochとサーバーplanを照合する。Apply応答不明は保存したAfterを現接続でVerifyしてstateを再読し、typed拒否と区別する。
- AC5: 現行の通常state/PTY購読を使い、既存Graph選択とTUI wireを維持する。modalと `inputBlocked` によりフォーム中のPTY入力を止める。
- AC-I1: ツールバーのボタンで開き、取消/Escapeで送出前に終了する。送出後は閉じても操作記録から結果を再確認する。
- AC-I2: 候補選択→Prepare→影響の確認→明示の「移す」。連続操作はawait前の送出ロックで一回に制限する。
- AC-I3: ネイティブの選択部品とボタン、Tab循環・Escape・結果確認を用いる。変換中のキーによる確定・閉鎖を抑止する。
- AC-I4: modalの初期focus、起点の有効性、送信時の選択・focus、移動先のfresh描画を判定材料とする。閉じたフォームを応答で再表示しない。
- AC-I5: modalのinertと入力制御でキー・paste・wheel・pointerを分離する。閉鎖後に現在のビューとrunの描画を使ってPTY入力を再開する。
