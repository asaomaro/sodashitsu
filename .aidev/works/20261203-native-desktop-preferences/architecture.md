# Linuxデスクトップ設定の構造設計

## アーキテクチャ概要

設定窓のGTKスレッドが編集と表示を担当する。保存ワーカーが受理済みのI/Oを、試聴ワーカーが設定窓の一つの音声操作を所有する。設定の起動時解決は各既存コマンドから行う。[仕様](design.md)

```mermaid
flowchart LR
    UI[GTK 設定窓と草稿] -->|保存または再読込み| PW[設定ワーカー]
    PW --> Store[設定ストアと比較置換]
    Launch[立ち絵 接続先 リマインダー] -->|起動時に読む| Store
    UI -->|明示取得または試聴| Audio[設定窓の音声所有者]
    Audio -->|選択したプロファイルと専用パイプ| CLI[同梱の soda voice]
    Reminder[リマインダーの音声所有者] -->|同じ起動部品| CLI
    CLI -->|lease と回収| Core[既存 Python CORE]
    CLI -->|再生と回収| ALSA[既存 ALSA 出力]
```

## コンポーネント / モジュール

| 場所 | 責務と依存 |
|---|---|
| `crates/desktop-assistant/src/preferences.rs` と新規 `portrait_catalog.rs` | `preferences` は現行文書の型・検証、全設定の比較置換、`settled`、端末UUIDを所有する。`portrait_catalog` はGTKに依存せず、4素材のID・名前・既定値を一か所に置く。実画像とフレーム情報は `linux/portrait_window.rs` が所有し、カタログの型付きIDと対応させる。 |
| `crates/desktop-assistant/src/main.rs` と `src/linux/{portrait_window,live_portrait_window,reminders_window}.rs` | 一起動で同じ設定スナップショットから明示値と省略値を解決する。明示接続先を使う既存経路は設定読込みの成否に依存させない。既存窓での一時操作はその窓が所有する。 |
| 新規 `crates/desktop-assistant/src/voice_profile.rs`、既存 `reminder_voice.rs`、新規 `settings_voice.rs` | `voice_profile` は現行プロファイルの読取り、妥当性検証、同梱 `soda` の引数と環境の組立てを共有する。`reminder_voice` は新着告知を保持する。`settings_voice` は明示取得と試聴の一子、パイプ、停止と結果を所有する。双方から同じプロファイル定義を使い、GTKからは作業の要求と状態だけを扱う。 |
| `crates/server/src/runtime/voice/{mod,wire}.rs`、`crates/server/src/bin/soda/voice.rs`、新規 `crates/protocol/src/voice_speakers.rs` | `Worker` がPythonとの要求・leaseを所有する。`wire` はPythonの応答フレームを検証し、CLI用の話者行へ投影する。CLIは終了済みワーカーの結果をstdoutへ出す。`voice_speakers` はCLI出力の話者行と制約を定義し、CLIとdesktopが同じ検証を使う。Python固有の応答構造はserver内に留める。 |
| `crates/desktop-assistant/src/linux/settings_window.rs` と `settings_window/draft.rs` | GTKコントローラーがフォーカス、親付きダイアログ、表示と閉鎖を所有する。`draft` はGTK型を持たず、保存基準・候補・草稿・項目世代を扱う。設定のI/Oワーカーは `Store` を使い、GTKのウィジェットを扱わない。 |

## インターフェース / データモデル

- `Preferences` は正規化済み `server_origin`、`PortraitPreferences`、`VoicePreferences`。`Store::load` は `Result<Option<Preferences>, Error>`、`save` は `Option<Preferences>` の比較元と `Preferences` の候補を受け取る。文書の有無は比較に含め、読込み失敗時は既知の欠落として扱わない。起動側への読み出しと `desktop-device.json` の入口を保つ。
- `Draft` は検証前のURL文字列と編集項目ごとの世代を持つ。プロファイルパスと話者上書きは一組。一件の `SaveRequest` は処理ID、比較元、検証済み候補、受付時の項目世代を保持する。保存結果は処理ID付きで戻し、表示から切り離した状態でも完了を受け取る。
- 音声の `Start` は処理ID、音声の編集世代、操作（一覧取得または試し聞き）、プロファイルパス、試し聞きなら話者上書きを持つ。結果は同じIDと世代付き。一覧の結果にはプロファイル内既定話者IDと、CLIが出した `{id, name, style}` の行を含める。開始枠は一件。停止と終了は開始枠とは独立した制御で送り、世代更新が開始より先に観測された処理は起動しない。
- CLI出力は一つの改行付きJSON配列で、`voice_speakers` の共通型と上限を使う。PythonのUUIDとレスポンス種別は `Worker` の内側で照合し、設定窓はOS上の子所有と自分の処理IDで結果を照合する。

## 処理フロー / シーケンス

1. 保存ボタンはスナップショットを一件受理する。ワーカーは比較元をロック下で再読込みし、一致した場合だけ候補を原子的に置換する。成功後は保存基準を更新し、受付時から世代が変わった項目は草稿に残す。既知の失敗は草稿と比較元を残し、競合・結果不明は再読込み後まで保存を止める。
2. 再読込みの保持を選んだ場合は、読込み開始時の変更項目に、読込み中の編集項目を加える。最新の保存値にその項目の草稿だけを載せ直し、同じ項目に別窓の変更があれば表示する。破棄を選んだ場合は処理中の入力を止め、読込み成功時に草稿を置き換える。読込み失敗なら元の草稿を保持する。
3. 一覧取得では親が両端非ブロッキングの専用パイプを作り、書込み端をCLIに渡して親側の書込み端を閉じる。親は読取り・上限・EOFと子の終了を並行して観測する。CLIはPythonを回収してから出力する。試聴は同じ親所有者が既存の `speak` を起動する。SIGTERMは直接子へ送り、CLIがPythonまたはALSAを回収する。親は終了を確認するまで開始枠を返さない。
4. 状態の表示は現在の音声世代と一致した結果だけを受け入れる。操作が古くなった場合も、その操作の終了通知は所有枠を解放するために消費する。他の処理の状態や草稿を更新することはない。

```mermaid
sequenceDiagram
    participant GTK as 設定窓の制御
    participant Store as 設定ワーカー
    participant Audio as 音声所有者
    participant CLI as soda voice
    GTK->>Store: 保存の受付
    GTK->>Audio: 一覧取得または試し聞き
    Audio->>CLI: 一子を起動
    GTK->>GTK: 閉鎖を確定して受付停止・子ダイアログ閉鎖・主窓を隠す
    GTK->>Audio: 音声世代を失効して停止
    Audio->>CLI: SIGTERM
    par 保存の確定待ち
        Store-->>GTK: 受理済み保存の確定結果
    and 音声の回収待ち
        CLI-->>Audio: 子孫の回収後に終了
        Audio-->>GTK: 直接子の回収と所有終了
    end
    GTK->>GTK: 結果を報告してメインループ終了
```

閉鎖通知で保留中の保存を捨てない。開始受付を閉じ、既に渡した保存は先に処理してから設定ワーカーを終了する。二つのワーカーの終端をGTKのメインループで待ち、終了を通知できる処理が残っている間はGTKスレッドで `join` しない。窓が隠れた後の結果はウィジェットに書き戻さず、終了時に必要な失敗だけを報告する。

## 設計判断

- 素材、プロファイル、話者出力の定義は各利用経路が同じものを参照する。Gtk画像資産、Pythonフレーム、管理APIの依存をその共通部品へ広げない。設定窓の操作世代と既存リマインダーの新着基準・停止は別の所有者に置く。
- ストアは競合を検知し、草稿の載せ直しは設定窓の状態処理が行う。ストア内で編集項目を併合する案では最新値の表示と明示再保存の責務が分散する。終了処理は所有の回収を待って完了し、外側のCLIだけを強制終了する経路を置かない。[決定記録](decisions.md)

## tasks への申し送り

| 順序 | 作業単位とファイル所有 | 確認 |
|---|---|---|
| 1 | ストアと立ち絵の起動適用。`preferences.rs`、素材カタログ、`main.rs` の入口・接続先、静的・連動立ち絵。 | 全設定のCAS、不正文書、次回起動、明示優先を独立点検。 |
| 2 | 話者CLIと音声所有。serverのvoice、protocolの話者出力型、desktopのプロファイルと二つの音声所有者、リマインダー起動時設定。 | 実CORE照会、期限・上限・取消・終了、既存読み上げを独立点検。 |
| 3 | 設定GTKと草稿。`settings_window.rs` と `draft.rs`。1と2の入口を結線する。 | 草稿の競合復帰、閉鎖時の保存・音声所有、操作と焦点を確認。状態・所有は独立点検。 |
| 4 | 通常利用の結合検証と利用案内。隔離GTK・CORE・ALSA・PTY、旧通常配布物を使う負対照、利用手順。 | 全ACの証拠を整理し、全体の点検へ渡す。 |

モジュール登録が必要な箇所は追加する側の作業で扱う。同じ作業ブランチで表の順に進め、実装の結合と検証は一つの利用単位として行う。
