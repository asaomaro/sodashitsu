# T3 のブラウザ共有設定

採用した `SettingsDialog`、Pinia の setter、`ThemeController` を使う。共有設定の正本は接続先 Rust の `web-preferences.json`。ブラウザには確定値の起動用控えと端末固有の設定を置く。path などの編集中の値は採用画面の確定操作で送る。

## 現行 WS と保存形式

- `web_preferences_get {}` は `{revision, values}` を返し、その接続の更新購読を開始する。`web_preferences_changed {revision}` は再読込の合図。購読は接続とともに終了する。空の状態は `{revision:null,values:{}}` で、採用 Vue の `load*` が既定を適用する。
- `web_preferences_patch {expected_revision,set,reset}` の成功応答は確定した `{revision,values}`。`expected_revision` は現在読んだ非 nil UUID または未保存時の `null`。`set` は下表の型付きフィールドを持つ部分オブジェクト。指定した値はすべて非 null で、複合フィールドは全体を置き換える。`reset` は削除するフィールド ID の明示配列。同じフィールドを両方に載せる、`reset` に同じ ID を重ねる、双方を空にする要求は拒否する。どちらにもない項目は維持する。複数項目の変更は一度に確定する。
- 保存形式は `{schema_version:1,revision:UUID,values}`。未知のフィールド・列挙値・版と重複キーを拒否し、破損したファイルはそのまま拒否する。意味のある変更がないときは revision を維持する。`tabBarAlways` の自動、固定しない明暗テーマ、最後のキー割り当て・色上書き・行設定を消す操作は `reset`。キー割り当ての空配列 `[]` は明示的な割り当て解除なので保存する。
- 全体の上限は保存文書と確定 `values` が各 256 KiB、WS のパッチ要求がフレーム全体で 256 KiB。WS の既存 JSON 予算（深さ 12、4,096 ノード）内で文書を検証し、合成後の文書にも同じ制限を適用する。パッチのメソッド別上限を設定する。共有 UI で上限エラーを表示し、項目を黙って切り捨てない。

## T3 で保存するフィールド

名前は採用 store の保存キーに揃える。Rust は型・許可キー・上限を検証し、UI は採用コードの正規化と入力検証を使う。内部は閉じたField enumをキーとするopaque Valuesで、Deserialize時と合成時に各値の型・複合構造を検証する（D13）。未検証mapや未知キー保持のpassthroughは公開しない。

|フィールド|型と上限|
|---|---|
|`theme`, `themeLight`, `themeDark`, `themeAuto`, `buttonTheme`, `uiStyle`|採用 `protocol/theme.ts` の `ThemeName`、`themeAuto` は bool、`ButtonThemeMode` は `none/actions/features`、`UiStyle` は `classic/modern`。固定テーマ選択は `theme` と `themeAuto:false` を一度に送る。|
|`themeOverrides`|`{light?,dark?}` の層ごとに `uiTokens.ts::CSS_VARS` の固定キー（現行20件）と色文字列（各256 UTF-8バイト）。実際に適用できる `<color>` は採用 `themeOverrides.ts::isValidCssColor` で判定する。|
|`statusSymbols`, `keyboardLockInFullscreen`, `viewTitleVisible`, `paneAgentNameVisible`, `paneOuterBorders`, `paneGaps`, `tabBarAlways`|bool。`tabBarAlways` を削除すると様式の既定に従う。|
|`paneFrameThickness`, `paneBorders`, `tabBarPosition`, `tabBarRight`, `tabBarRightSeparator`|それぞれ `thin/default/thick`、`always/auto/off`、`top/bottom`、`tabBarRight.ts::TabBarRightEntry[]`（16件）、文字列（8コードポイント）。固定文字は80コードポイントまで。固定文字と区切りの制御文字を拒否する。|
|`keys`|`keys/keyPrefs.ts::serializeKeyPrefs` の `{prefix?,bindings?,navigate?,commands?}`。`bindings` と `navigate` のキーは `ACTIONS` と `NAVIGATE_KEYS` の各 ID。コマンド ID は `COMMAND_ID_RE`（64 ASCII 文字まで）、200件まで。各キー列は32件、1件64 UTF-8バイトまで。入力と適用は採用の chord 解析と予約キーの検証を使う。|
|`sidebarRows`|`{spaces?,agents?}`、値は `sidebar/rowLayout.ts::RowLayout`。区画ごとに16行、行に16トークン、トークンに16条件。独自トークン名は `$` に続く32 ASCII 文字まで。条件文字列は採用と同じ256 UTF-16単位まで。色は `#RGB` または `#RRGGBB`。|
|`workspaceSort`, `agentSort`, `ungroupedCollapsed`, `collapsedAutoGroups`|`opened/name`、`grouped/priority`、bool、サーバーが返した自動worktreeグループキーの重複なし配列（256件、各128 UTF-8バイトまで）。手動グループの折りたたみは編成機能が保存する。|
|`scrollback`, `newCwdPolicy`, `newCwdPath`|`auto` または0〜10,000の整数、`follow/home/current/path`、NUL を含まない4,096 UTF-8バイトまでの文字列。空や相対パスは保存でき、実際に開く場所と代替の通知は端末作成APIが決める。行数の適用は現在の native terminal の上限に従う。|
|`displayPanelInitial`, `displayPanelDock`, `displayBandEdge`|`open/collapsed`、`protocol/display.ts::DisplayDock`、`DisplayEdge`。パネル・帯の初期表示に使う。|
|`notify`, `notifyHintPending`, `notifyHintDone`, `onboarding`|`notify` は `NotifyPrefs` の `{toast,desktop,sound}`、通知案内の2項目は bool、`onboarding` は完了を示す `false`。|

端末固有の `sidebarWidth`（240px、範囲160〜360px）、`sidebarCollapsed`、`sidebarSectionRatio`（有限で `0 < ratio < 1`）、`sidebarSectionsCollapsed`、`fileLocality`、`displayPanelWidths`、`displayLayout` は `DEVICE_LOCAL_PREF_KEYS` に従う。pane ID を使うレイアウトの控えは機器に属する。ブラウザの通知許可・音声の解禁も端末固有。スクリプト付き表示の許可、要約、追加ログイン、履歴・既読、ビュー用タブの実体はそれぞれの現行機能が所有する。エージェントの操作・フッター・ステータスラインなど後続で結線する項目は、対象機能で必要になった型を明示して追加する。Windows の `shellCwdTracking` は対応する端末処理とともに扱う。

## 保存と反映

`agent_summary/settings.rs::SummarySettingsStore` と `ws/summary_settings.rs::Screen` を実装の起点とする。通常ブラウザの実接続 grant を使い、接続ごとに保存応答待ちは1件。受理した保存は接続の応答待ちから独立した有界キューが保持する。`StateFiles::checked_parent` と既存の persist operation で現在のファイルを照合し、リビジョンが一致した変更を `PreparedWrite::commit_with_publication` の認証境界で確定する。物理結果を読み戻せた値だけを公開する。CAS 不一致は競合として再読込。送信後の切断・期限切れで結果を受け取れない場合は結果不明として再接続後に現在値を読む。先の要求は自動再送しない。現在値が意図と一致しても失われた応答を復元した扱いにはしない。

`writePrefs` の通知は上表の許可リストで振り分ける。外観の即時プレビューは既存 setter で続け、`replaceSharedPrefs` と `applyPrefsToStores` の反映経路は現行 API の確定値に使う。起動用キャッシュは確定した共有値だけから作る。受け取った変更通知は保存応答待ちが終わってから再読込し、UUID の大小で適用順を決めない。他の機器・旧接続の応答は適用しない。競合、拒否、結果不明を表示し、現在値が確認できればその値へ戻せるようにする。専用設定は汎用設定の反映で初期化しない。旧 `SharedPrefs` の未知キー保持、初回 seed、キーの移送、無差別な `sharedPrefsOf` は使わない。

代表検証は、空状態から既定表示する際の無送信、テーマと自動切替の一括保存と再起動、キーの明示解除と既定復帰、端末固有設定の非送信、2接続の競合、保存中の切断と再読込、未知フィールド・版・上限超過の拒否、専用設定の維持を確認する。
