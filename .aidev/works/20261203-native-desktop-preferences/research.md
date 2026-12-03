# Linuxデスクトップの立ち絵とCORE音声の設定調査

## 調査の問い

- Q1（AC1、AC6、AC7） 現行GTK設定と保存処理のどの保証を引き継げるか。別窓との競合や遅い保存結果に対し、何を拡張する必要があるか。
- Q2（AC2、AC3） 立ち絵とリマインダーはどこで起動値を読み、手動とシステムの動きの抑制をどう扱っているか。
- Q3（AC1、AC3〜AC5） 既存のローカルCORE資産で話者名・スタイルを取得できるか。試し聞きの停止、子の回収に使える部品は何か。
- Q4（AC-I1〜AC-I5） 現行設定窓とGTKのコントロールから、選択、保存、取消、キーボードとフォーカスにどの操作を継承できるか。
- Q5 固定TS版の設定項目のうち今回と既存のRust利用経路に対応するものは何か。台帳の残りは何か。

## 判明した事実

### Rust版の保存と起動

- 設定入口は `soda-desktop-assistant settings`。現行 `desktop.json` はスキーマ1で `server_origin` 一項目を保持し、未対応版や未知項目を拒否する。`desktop-device.json` は別に管理される。書込みは非公開の保存先、ロック、置換直前の比較、原子的置換を使う。比較対象は現在のURLのみで、設定項目を増やす場合は競合判定と読書きの対象も検討する。保存を受理した後は窓が先に閉じても処理の終了を待つ。置換済みで後片付けだけが失敗した場合も区別する。根拠は A1、A2、および [接続先設定の検証](../20261122-native-desktop-connection-settings/test-result.md)。
- 現行設定窓は［保存］［再読込み］［閉じる］を持ち、URLを入力する。保存と読込みの間は入力欄を無効にし、結果の描画は欄の文字列を置き換える。競合・不正形式・結果不明の後は、再読込みで比較元を取り直す。保存中も新しい入力を続ける今回の基準には、既存の置換処理だけでは対応できない。根拠は A2。
- 接続先は明示URLを優先し、省略時に保存先を読む。接続済みの通知窓が別サーバーへ移らないことは検証済み。立ち絵は現在、CLI解析の段階で4素材の既定値とサイズを確定するので明示指定と省略を区別できない。連動窓では手動ボタンの状態とGTKの `gtk-enable-animations`、表示・担当の状態を合わせて動きを判定する。手動ボタンの状態は窓内に留まる。静的立ち絵にアニメーションはない。根拠は A3、A4、および [連動立ち絵の検証](../20261203-native-desktop-live-portrait/test-result.md)。
- リマインダーは起動時の `--voice-profile ABS` を `Voice::start` へ渡す。プロファイルを指定しても初期状態は無効で、窓で有効にする。プロファイルはPython実行ファイル、音声資産・runtime・dataの各ディレクトリ、CORE版、話者IDと、任意のPythonモジュール探索先・再生デバイスを持つ。既存の新着読み上げには停止・ミュート・失効と終了の所有があり、設定窓から任意の試し聞きを受ける操作はない。根拠は A5、A6、および [リマインダーの検証](../20261203-native-desktop-reminders/test-result.md)。

### CORE話者情報と所有

- rootが既存Pythonの `dispatch.py:16`、`resident.py:1`、`runtime.py:32` を確認した。`operation: speakers` はローカルAPIの `GET /speakers` を処理し、`{kind: "json", value: [...]}` で話者メタデータを返す。話者に `name` と `styles` があり、スタイルには `id`、`name`、`type` がある。residentはJSON Linesで起動・要求・終了を受け、要求IDに対応した結果を返す。既存合成と同じバージョン確認とプロセス所有の境界内で呼び出せる。根拠は A7、A8、および [試験コード](evidence/research-speakers-probe.py)。
- rootの実現性試験では、既存PythonとCORE 0.17.1（CPU）を私有user/mount/net/pid名前空間と一時データで起動した。同じワーカーへUUID付きで2回要求し、ともに52話者・136スタイルを同じ順序で返した。応答は各18,747 bytes、プロセスと試験コマンドの終了コードは0。コマンド全体は1.683秒、試験の内部計測は約1.600秒。音声再生なし。Python 13ファイルのSHAは試験前後で一致し、rootの製品入力凍結台帳でも1,824入力の前後一致を確認した。実測した件数・サイズ・時間は、この試験の資産と環境に依存する。根拠は [結果](evidence/research-speakers-receipt.json)、[実行記録](evidence/research-speakers-command.json)、[出力](evidence/research-speakers.log)、`.git/aidev-notification-fixtures/desktop-preferences-primary/source-freeze-research-speakers-v1.json`。
- Rustの `Worker` で現在公開される要求は合成。`soda voice` の操作も `synthesize` と `speak`。既存Pythonの照会を使うには、Rust側で応答サイズと期限を制限した要求・結果の検証と、設定窓へ届く経路が必要。既存のRust側には有界の行読取り、WAV応答でのUUID照合、取消時のlease回収、構造を制限したJSON読取りがある。既存の音声ワーカーは起動60秒、合成120秒、終了3秒、回収3秒の期限を持つ。話者照会に適した上限は設計事項。根拠は A7、A8、A9。

### UIの規範と受け入れ基準

現行GTK設定の明示保存・再読込みと、固定TS版の自動保存を比較した。TS版は変更パッチを直列に保存し、古い結果で新しい入力を上書きせず、不正項目が他項目の保存を妨げない。現行GTK版は利用者が保存を明示でき、別窓との競合と終了時の処理所有が既に検証されている。今回は明示保存を採り、入力を保持する保証を追加する方向が要件に合う。TS版の試し聞きは保存済みの有効設定を要求し、編集中の声の選択を試聴に使う。本workでは保存前の試し聞きを求めるため、有効化の扱いを設計で決める。TS版は音声条件が変わると再生を止める。根拠は固定版 `settings.js:60–112`、`main.ts:1303–1309`、`main.ts:1834–1837`、[原典照合の索引](evidence/root-primary-settings-inventory.json)、[既存設定の検証](../20261122-native-desktop-connection-settings/test-result.md)。

| 受け入れ | 確立した操作・現行の根拠 | 設計・検証に渡す事項 |
|---|---|---|
| AC-I1 開閉、読めるラベル | 既存設定窓の入口と閉じるボタン。`GtkFileChooserNative` は親窓を持つOpen/CancelとGTKのダイアログへのフォールバックを提供する。`GtkComboBoxText` は名前で読める項目と安定IDを持てる。 | 設定入口を継続し、窓とファイル選択の取消で草稿がどこまで残るかを示す。ファイル名、話者とスタイル、状態に読める名前を付ける。 |
| AC-I2 確定、取消 | 現行の明示保存・再読込み。ファイル選択のOpen/Cancelは対象パスを決める操作。 | パスを選ぶこと、試し聞き、設定保存を独立させる。草稿の取消、再読込みに伴う保持・破棄、競合と結果不明の表示を決める。 |
| AC-I3 キーボード | 標準のGTK選択、ボタンと `GtkSpinButton` の範囲付き数値入力。GIRでは数値の桁を収める幅指定を推奨。 | Tab移動、選択、数値入力、試し聞きと停止、保存・取消、閉じる操作を実GTKで通す。 |
| AC-I4 フォーカス | GTKの親付き選択窓と、現行設定の独立窓。現行の設定描画には、非同期結果が新しい編集を保持する保証がない。 | 親窓に戻るときの焦点、主窓閉鎖時の復帰、保存や音声結果で焦点が動かないことを観測する。 |
| AC-I5 周囲の操作 | 現行の設定窓は管理サーバーへ接続せず、端末入力を送る経路を持たない。 | 設定窓のキー・スクロールが他の端末に届かず、状態表示から別窓を前面化しないことを実GTKとPTYで確認する。 |

GTKの照合範囲は3.24.41 GIRの `GtkComboBoxText:40892`、`GtkFileChooserNative:58838`、`GtkSpinButton:141070`。既存窓の根拠は A2。[GTK参照の索引](evidence/root-primary-gtk-settings.json)

### 固定TS版の設定項目と対応

対象はスナップショット `176b20258b2082fa92b70abebc07e08e3023caef`。rootが `packages/desktop-assistant/assets/settings.js`、`packages/desktop-assistant/src/controller.ts` と `main.ts`、`packages/protocol/src/desktopAssistant.ts` を参照した。項目の対応は、現行新規利用者向けの機能範囲を確認するために用いる。[原典照合の索引](evidence/root-primary-settings-inventory.json)

| 利用機能と固定TS版の項目 | 現行Rustの利用経路 | 今回の対応・残り |
|---|---|---|
| 同梱キャラクター・サイズ（`characterId`、`characterSize` 64〜512） | 4素材の静的・連動立ち絵と起動時のCLI指定 | 設定窓で選択して保存し、通常起動に適用する。 |
| 手動とシステムの動きの抑制（`reducedMotion`、`followSystemMotion`） | 連動窓の手動切替とGTK設定の反映 | 手動の設定値を保存する範囲とシステム抑制との関係を設計する。システム抑制に従うかの個別設定は既存Rustにない。 |
| 音声有効・ミュート・CORE版（`voiceEnabled`、`mute`、`voiceCoreVersion`、`voiceProvider` の `core`） | ローカルCORE CLI、リマインダーの起動時プロファイルと窓内操作 | 手元のCORE版と資産を指定するプロファイル、COREワーカーが返す話者、有効・ミュートを設定し、リマインダーの通常利用に反映する。 |
| 音声の試し聞き・停止（画面操作） | CLIでの合成・再生・停止、リマインダー新着時の再生・停止 | 設定窓の編集中の選択で明示試聴し、合成と再生を停止する。 |
| OS読み上げ、外部VOICEVOX、立ち絵と声の連動（`voiceProvider` の `system`／`voicevox`、`voicevoxOrigin`、`voicevoxStyleId`、`voiceFollowCharacter`） | ローカルCOREの経路を受け入れ済み | 他の音声経路と、素材の選択に合わせた音声の切替は残る。 |
| 表示方法・テーマ・窓の重なり順（`mode` の `character`／`tray`、`appearance`、`colorTheme`、`windowLayer`） | 個別のGTK窓と立ち絵 | トレイ、テーマと窓の重なり順の設定は残る。 |
| 浮遊とアイコン、窓の位置（`idleFloating`、`iconRotation`、`position` の画面ID・座標） | 連動立ち絵の窓移動と表示領域の調整を受け入れ済み | 浮遊・アイコンの追加設定と位置の永続化は残る。 |
| 全体の起動（`enabled`、`launchAtLogin`） | CLIから必要な窓を明示起動 | 全体の有効化やログイン時の起動管理は残る。 |
| エージェント設定・通知（`agentProfiles`、`captainKind`、`notificationSummary`、`quietFullscreen`、`remoteNotifications`） | 専用会話の通常操作、通知窓、端末別リマインダーを別途受け入れ済み | 関連機能の日常操作は既存の経路を使う。エージェントの選択と通知方針の設定は今回の受け入れに含めない。 |
| プラグインと素材（`allowPluginCharacters`、`allowPluginViews`、`allowPluginActions`、素材の取り込み） | 同梱立ち絵と独立した拡張機能 | 設定窓から追加素材やプラグインの表示・操作を選ぶ経路は残る。 |
| OCRと文字起こし（`ocrProvider`、`ocrEnabled`、`ocrExecutable`、`ocrLanguage`、`transcriptionEnabled`、`transcriptionProvider`、`transcriptionOrigin`） | 本調査の対象経路外 | 対象機能と設定の受け入れは残る。 |
| 接続先URL（`serverOrigin`） | Rust設定で保存し、次に開く通知・会話に反映 | Rust版の既存の設定と起動経路を継続する。 |
| 保存形式の `version` | Rust版独自の `schema` | Rust版の既定値と形式検証を扱う。 |

固定進捗の `T10.01.settings-actions` は音声・外見などの設定と永続化・実利用を示し、今回の4素材・ローカルCOREを超える設定項目が残る。`T10.04.desktop` はデスクトップの通常操作からの合成・再生・停止と途中取消・終了の実機確認を示す。実現性試験は依存先からの話者取得だけを観測した。設計で従来のリマインダーと今回の試し聞きが台帳の通常経路を満たす条件を特定し、最終検証の証拠で状態を判断する。固定の項目・重みを基準とする。[進捗台帳](../../../docs/migration/progress.json) [親workのT10](../20261115-native-sodashitsu/tasks.md#t10)

## 影響範囲

- GTK設定の読込み、草稿、保存・取消・再読込み、声の選択と状態表示。設定ストアと、次に開く静的・連動立ち絵およびリマインダーの起動値。
- ローカル音声の話者照会、試し聞きと停止。既存のCOREワーカー、再生プロセス、その起動・取消・回収の契約に関係する。
- 設定の既存利用先には通知、会話、連動立ち絵の接続先がある。設定の書換えと別に端末IDが保存される。根拠は A1、A3、A4。

## 実現性 / リスク

- 無改変のPython経路で話者情報を得られることは確認済み。新しいRustの照会API、そのCLIとGTK連携、不正・過大応答の扱い、合成と再生の停止は、この試験結果からは確定できない。ABIや保存構造の互換性を前提にせず、現在のローカル経路で観測する。
- 既存の保存は単一項目を前提に比較する。設定項目が増えると、古い画面の全項目から保存を組み立てるだけでは他窓の変更を失う可能性がある。保存比較の対象、保存中の草稿の所有、競合解消後に再送する内容を設計で扱う。
- 話者照会と試し聞きは非同期で、変更前の結果が変更後に到着し得る。取消要求を出した後も子の終了確認が必要で、状態の表示と子の回収の両方を検証する。

## 実装アンカー

| ID | 現行の位置 | 起点 |
|---|---|---|
| A1 | `crates/desktop-assistant/src/preferences.rs:53` `Document`／`:106` `Store::load`／`:119` `device_id`／`:156` `Store::save`／`:219` `saved`／`:229` `settled` | 現行形式と比較保存、端末UUIDの分離、確定済み置換の扱い。`:319` 以降に古い書き手・不正形式・後片付け・期限と所有の試験がある。 |
| A2 | `crates/desktop-assistant/src/linux/settings_window.rs:30` `run`／`:72` `work`／`:123` `load`／`:139` `window`／`:242` `render`／`:272` `error_message` | 設定ワーカーとGTKの状態表示、受理済み保存と窓閉鎖、明示保存・再読込み。 |
| A3 | `crates/desktop-assistant/src/main.rs:40` `endpoint`／`:118` `run`、`crates/desktop-assistant/src/linux/portrait_window.rs:16` `ARTWORKS`／`:57` `Options::parse`／`:130` `run` | 接続先の明示値と保存値、コマンド入口、素材とサイズの解決。 |
| A4 | `crates/desktop-assistant/src/linux/live_portrait_window.rs:20` `run`／`:98` `animates`／`:195` `animation`／`:520` `reduced`／`:843` `connect_gtk_enable_animations_notify` | 連動窓の起動、抑制・表示状態・担当の組合せ、システム状態の監視。 |
| A5 | `crates/desktop-assistant/src/linux/reminders_window.rs:18` `run`／`:75` `Voice::start`、`crates/desktop-assistant/src/reminder_voice.rs:28` `Profile::load`／`:84` `Profile::spawn` | プロファイルの決定と既存CLIの実行。読み込みは上限8 KiB、`O_NOFOLLOW`、通常ファイル、絶対パス項目を確認。実行時は環境を明示して `SODA_SESSION` を渡さない。 |
| A6 | `crates/desktop-assistant/src/reminder_voice.rs:137` `Event`／`:158` `State::new`／`:187` `State::cancel`／`:196` `State::update`／`:278` `Sender`／`:293` `Voice::start`／`:333` `run` | 初期は無効、既存の停止世代、上限付き保留、単一の再生子と終了・回収。 |
| A7 | `crates/server/src/bin/soda/voice.rs:17` `USAGE`／`:32` `Options::parse`／`:105` `run`、`crates/server/src/runtime/voice/mod.rs:26` 時間上限／`:128` `Worker::start_cancellable`／`:198` `synthesize`／`:256` `shutdown`／`:335` `ActiveRequest` | CLI操作、ワーカーの所有、取消時のlease回収。 |
| A8 | `crates/server/src/runtime/voice/wire.rs:13` `read_line`／`:47` `ready`／`:69` `wav`、`crates/server/assets/voice-core/dispatch.py:16`／`resident.py:1`／`runtime.py:32` | 有界フレーム、応答IDの照合、無改変のPython側の話者メタデータ処理。 |
| A9 | `crates/protocol/src/json.rs:14` `Limits`／`:174` `parse`／`:262` `encode` | 入出力バイト数、深さ、ノード数に上限のあるJSON。読込みでは不正UTF-8、重複キー、文書後の余分なデータを拒否する。 |

設定の話者一覧と試し聞きのUI、Rustの話者照会用CLI/APIのシンボルは新設範囲で未特定。

## 実装時の注意

- Python資産は無改変で使う。手元の実COREには `/home/asaomaro/.local/share/sodashitsu/voice-core` の `python` と `runtime` が既にあり、検証では読み取り専用で参照する。プロファイルやPythonの書込み先には一時データを指定する。実 `aplay` は `.git/aidev-notification-fixtures/reminders-primary/alsa/usr/bin/aplay`、Xvfbは `.git/aidev-notification-fixtures/gui/usr/bin/Xvfb`。研究用の結果は同じfixtures下の `desktop-preferences-primary` にある。既存release targetを再利用し、ALSAの出力は隔離したfile/null sinkで観測する。根拠は [試験コード](evidence/research-speakers-probe.py)、[リマインダー検証](../20261203-native-desktop-reminders/test-result.md)、[リポジトリ規約](../../../AGENTS.md)。
- 現行Rustの設定文書に正規の既定値を追加する場合も、未知版・不正形式の拒否、原子的保存、隔離した端末IDを継続する。固定TS版の保存形式は製品の入力に加えない。根拠は A1、[移行方針](../../../docs/migration/policy.md)。

## design への申し送り

1. **適用時期とCLI。** 立ち絵の明示指定は項目単位で残し、省略した値を設定から解決する案が既存URLの利用に沿う。開いている窓を継続監視する案と次回起動で適用する案があり、現行URLの挙動に揃える次回起動適用を第一候補とする。連動窓での手動設定と、起動中も反映するOS側の動きの抑制は区別して示す。リマインダーの明示プロファイルと保存した有効・ミュート・話者のどの組合せが有効かを決める。
2. **無効・ミュートと試し聞き。** 自動読み上げの有効設定と明示試聴の許可を分ければ、初期の無効状態から声を選べる。ミュートが試聴も抑えるかは、音を出すと予想できる操作と既存リマインダーの停止範囲を考慮して決める。変更で停止する音声条件と、新しい試聴を開始できる回収完了時点も定義する。
3. **保存と編集中の値。** 全設定に対する原子的な比較保存を継続し、表示上は保存済みの基準、受理した保存内容、その後の草稿を区別する案を推す。別窓の変更時は明示的に比較元を読み直す案と、競合しない変更だけを併合する案がある。項目単位の再適用、再読込み時の保持・破棄、結果不明時の確認と再試行を決める。
4. **照会・再生の境界。** GTKへサーバークレートに依存させる案と、既存の同梱 `soda` CLI境界を使う案がある。既存の環境の限定とプロセス所有を再利用できるCLIを第一候補とする。話者リストの型・上限、複数応答の照合、一覧と試聴の世代、単一実行、停止と回収、遅延結果の破棄を定義する。CORE版は選択したプロファイルが指定する。
5. **台帳の完了範囲。** `T10.01.settings-actions` に今回の検証範囲と残りを記録する。`T10.04.desktop` は、本実装と既存リマインダーの受け入れを合わせて、定義されたLinux通常経路と途中取消・終了を網羅できるか判断する。他OS、OS読み上げ、外部音声などは対応する残項目に留める。
