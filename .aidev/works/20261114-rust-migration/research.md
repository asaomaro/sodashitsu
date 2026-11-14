# 調査: Sodashitsu の Rust 段階移行

状態: 承認済み（利用者の design 明示指定を受け CLI に記録）。製品実装・ライブラリ採用・稼働切替は未実施。
調査日: 2026-11-14。一次資料の照合は主エージェントが実施。

## 調査の問い

- Q1: 何を互換対象とし、どのコードを基準にするか。
- Q2: Vue を維持しても Rust 側に必要な端末処理は何か。PTY の復元と更新は同じか。
- Q3: Node.js 拡張を維持し、Rust 拡張を追加する際の通信・配布上の制約は何か。
- Q4: ネイティブ化する表示の操作・OS/メディア機能と WebView の責任境界は何か。
- Q5: 利用できる Rust ライブラリは何を提供し、何が未検証か。
- Q6: 軽量化をどう測り、どの単位で段階移行するか。

## 判明した事実

### F1: 比較元は稼働元の clean なソースを暫定基準にできる

稼働元 worktree `/workspaces/sodashitsu-main-live-assistant-agents` の HEAD は
`176b20258b2082fa92b70abebc07e08e3023caef`。調査時の tracked 差分は空だった。
26 ファイルの SHA-256・サイズ、確認時刻、ツールの所在を [source-manifest.json](evidence/source-manifest.json) に保存した。
別の `/workspaces/sodashitsu` には変更中の作業があるため、それを混ぜて移行基準にしない。
稼働中 dist とソースの同一性は未検証であり、この commit を「稼働バイナリと完全一致」とは扱わない。
参照元のファイル・プロセス・state-dir は変更していない。

### F2: 既存の観測では、維持する Node 拡張の負荷も大きい

保存済みの Linux 観測は6プロセス合計で PSS 約511 MiB、CPU 約25.6%（1コア100%）。
サーバ/TUI は PSS 約257 MiB、拡張群は約254 MiB。拡張 CPU 約16.2%は合計の約63%だった。
Windows の Electron 関連6プロセスは WS 約487 MiB、Python 2プロセスは約274 MiB。
これらは異なる OS の異なる指標で、合算して RAM 削減量を出せない。
観測は2分間で、完全アイドルではなく、末尾で調査用 probe も重なっている。
実行環境と条件は [計測証拠 README](../../../docs/migration/evidence/20261114/README.md)、数値は同ディレクトリの `summary.json` / `windows-sample.json` を参照。

初回 benchmark の499プロジェクト列挙は cold 約1.987秒、CPU 約1.893秒、readFile 約50.078 MiBだった。
ただし実際のメタデータ処理には25件単位のページングがあり、この benchmark を周期全体の実負荷として外挿できない。
`rchar` はソケット読み込みも含む。ディスク I/O と同一視しない。
根拠: 同証拠の `bench-results.json`、`report.factcheck.md`。
Rust 化だけで Node 拡張の CPU が消えるという根拠はなく、削減量の推定は比較実装後に更新する。

### F3: 通信互換は JSON と HTTP/WS の採用だけでは満たせない

端末は WS バイナリで `[type:u8][paneId長:u8][paneId:UTF-8][body]`。
OUTPUT=1、SNAPSHOT=2、INPUT=3。snapshot は cols/rows 各 u16LE と ANSI 文字列の UTF-8。
根拠: `packages/protocol/src/frames.ts:1`、`encodeSnapshotFrame:37`、`decodeFrame:66`。

現行ソースを直接 import して、入出力・日本語/絵文字・不正フレーム等8ケースの結果を
[protocol-fixtures.json](evidence/protocol-fixtures.json) に採取した。
再採取: `node evidence/probe-frames.mjs /absolute/source/packages/protocol/src/frames.ts`（work ディレクトリから）。
これは現行コーデックの観測であり、Rust 実装の合格を示すテストではない。
snapshot の不正 UTF-8 は現行では置換文字になる一方、拡張 NDJSON は拒否する（F7）。
この差を一律の UTF-8 方針で消さない。

WS の upgrade は Origin/Host、ready、認証、接続先ルーティングの順に検査し、401/403/404/503 等が分かれる。
local settings helper には同一マシン・loopback・中継除外等の追加条件がある。
根拠: `packages/server/src/ws/WsServerWs.ts:124`、`:168`。
JSON の省略/null/既定値、イベント順、購読解除、再接続、所有権も契約表へ分ける必要がある。
全 RPC の網羅表・golden fixture は未作成で、最初の契約 work の成果物とする提案を後述する。

### F4: Vue を残してもサーバと TUI の端末エミュレーションは必要

サーバの `Mirror` は単なる出力キャッシュではない。書込完了、ANSI snapshot、通常画面履歴、
wrapped 行の結合、title/cwd/progress、問い合わせ応答、リサイズを担当する。
`@xterm/headless` 6.0.0 と serialize 0.14.0 を使用し、DA/CPR/DECRQM/DECRQSS や色/画素問い合わせの処理もある。
根拠: `packages/server/src/terminal/Mirror.ts:33`、`:35`、`:107`、`:139`、`:185`、`:195`、`:247`。

TUI の `PaneTerminal` は snapshot 前に reset し、全角幅には Unicode11 の addon を使用する。
端末への問い合わせ応答はサーバ側だけが送る前提で、TUI は `onData` を接続しない。
根拠: `packages/tui/src/term/PaneTerminal.ts:53`、`:79`。
画面の文字だけ一致しても、モード・カーソル・通常/代替画面・再接続で差が出るため、
Rust の汎用 parser を選ぶだけでは AC5 の互換性は確認できない。

### F5: 保存からの復元と、動作中 PTY の handoff は別の経路

`SessionFile` の通常復元は保存 cwd に新しいシェルを作る方式で、動作中のプロセスは復元しない。
保存 schema は1で、後付けの optional/default 項目がある。
`groups` 省略は空配列、不正な `layout` / `repoGroups` はその部分だけ捨てる。
バックアップ読込と atomic 書込も契約に含む。
根拠: `packages/server/src/persist/SessionFile.ts:8`、`:151`、`:173`、`:196`、`:203`。

Unix の handoff は `execve` を越えて残した master fd と pid を引き取り、manifest に nonce/期限等を持つ。
Windows は supervisor/worker と broker を使う別経路。Unix の `adopt(fd,pid)` と同じではない。
さらに Windows の node-pty は同梱 ConPTY DLL を使う既定にして、Kitty keyboard の欠落を回避している。
根拠: `packages/server/src/handoff/HandoffManifest.ts:8`、`handoff/preflight.ts:8`、
`packages/server/src/pty/NodePtyBackend.ts:7`、`:29`、`WorkerPtyBackend.ts`、`packages/server/src/main.ts:38`。
Node→Rust の初回 live handoff は現行の仕組みから自動的には成立しない。計画停止の可否は利用者へ確認中。
Rust→Rust の将来更新とも分けて設計する。

### F6: Node 拡張の通信は維持できるが、native パッケージは新仕様が必要

現行拡張はシェル経由の別プロセス。POSIX は `/bin/sh -c`、Windows は絶対パスの ComSpec/cmd を使用する。
pane 用認証情報を環境から落とし、project scope の PATH から空/相対項目を除く。
実際の server URL は後段で補う。別プロセスであることは OS sandbox を意味しない。
根拠: `packages/server/src/extensions/extensionLaunch.ts:22`、`:53`、`:58`、`:72`。

配布の `PluginManifest` は schemaVersion=1、entry は `.mjs` 必須、files は128件以下。
1ファイル8 MiB、bundle JSON 32 MiB の上限があり、インストールはファイルを0600で書く。
user 拡張の起動 command は `process.execPath`、project は `node` で組み立てる。
根拠: `packages/client-core/src/node/pluginPackage.ts:15`、`:48`、`:60`、`:343`、`:357`。
Rust CLI の `current_exe()` へ機械翻訳すると JS を Rust 本体で実行してしまう。
native 配布には entry 種別、OS/CPU/ABI、実行権限、サイズ上限、Node の明示解決が必要。
既存の任意 command で Rust 実行ファイルを呼べることと、pack/install が対応することは別。

### F7: NDJSON は既に流量・停止・不正入力の詳細な契約を持つ

現行プロトコルは version1。主な制限は以下。単位は現行コードの定数による。
根拠: `packages/protocol/src/extension.ts:10`〜`:82`。

| 項目 | 現行値 |
|---|---|
| 同時拡張 / project roots | 各32 |
| 1行 | 4 MiB |
| request | 毎秒50、burst100 |
| 拡張ごとの受信 | 毎秒2 MiB、burst8 MiB |
| 全拡張の受信 | 毎秒8 MiB、burst16 MiB |
| 処理の譲り | 16行または8ms |
| stderr | 毎秒256 KiB、burst1 MiB |
| 連続する不正行の上限 | 20 |
| 送信キュー | 512行 / 8 MiB |
| 送信 stall | 30秒 |
| 停止 grace / wait | 2秒 / 3秒 |
| 再起動 backoff | 1〜60秒 |

CRLF と分割 UTF-8、空白行、長すぎる行の改行までの破棄、不正 UTF-8 の拒否を `LineReader` が担当する。
`ExtensionProcess` が有界送信・drain・受信制限・停止を組み合わせる。
根拠: `packages/server/src/extensions/lineReader.ts:4`、`ExtensionProcess.ts:380`、`:648`、`:699`。
Rust 拡張は stdout をプロトコル専用にして1行ごとに flush、ログは stderr。
JSON 中の改行を escape することと、フレーム区切りの改行を区別する。
上記の閾値を維持するだけでなく、超過時の応答/破棄/終了と順序を契約テストにする必要がある。

### F8: ネイティブ化は配置だけでなくメディアと権限の移植を含む

現行 local window は枠なし・透過、立ち絵は非 focus、通知は `showInactive()`。
明示的に会話を開く際も前面設定に従って focus/showInactive を切り替える。
根拠: `packages/desktop-assistant/src/main.ts:253`、`:418`、`:533`。

録音は getUserMedia/MediaRecorder、画面取得は getDisplayMedia、OS 音声には speechSynthesis を使用する。
録音の上限は25 MiB/300秒で、取得済み lease、取消や非表示時の track 停止、複数形式の選択がある。
Python 合成を残すだけでは、録音・OS 読み上げ・画面取得の代替にはならない。
根拠: `packages/desktop-assistant/assets/recording.js:84`、`:88`、`:94`、
`capture.js:26`、`tools.js:138`。各 IPC の role 別許可は `src/security.ts:63` 以降。
OCR/文字起こし/clipboard/素材導入も UI から呼べるため、機能表で漏れを検出する必要がある。

遠隔 Vue は preload なしの `WebContentsView` と永続 partition、local shell は別 partition/preload に分離され、
新しい窓・遷移を制限し、close で remote contents を閉じる。
根拠: `packages/desktop-assistant/src/main.ts:899`〜`:952`。
プラグイン UI は許可後に `assistant.app_open` を呼び、同じ `openPanel` へ進む。
独立した第三の常駐 HTML 窓とは確認されなかったが、この経路も WebView の機能表に含める。
根拠: 同ファイル `:1351`〜`:1387`、`assets/apps.js:9`。

### F9: 現行設定は自動保存であり「保存/取消」ボタン式ではない

change/Enter で変更した項目だけを検証し、直列に保存する。保存直前に最新設定を読み、
他の窓の位置/船長変更を上書きしない。失敗した patch の再試行と、無効な draft の表示もある。
根拠: `packages/desktop-assistant/assets/settings.js:60`〜`:108`。
要件 AC-I2/I3 の「保存/取消」を、全項目の明示保存/rollback と解釈すると現行操作を変える。
**design 前の調整事項**として、自動保存を維持し、取消の対象は未確定 draft/録音等と明確化する案を提示する。
要件の意味変更は未承認で、調査工程で書き換えて採用済みにはしない。

## 影響範囲

```mermaid
flowchart LR
  vue[既存 Vue / client-core] <-->|HTTP / WS JSON / binary| server[サーバ状態・認証・端末 Mirror]
  tui[TUI / sodactl] <--> server
  server <--> pty[PTY / OS supervisor / handoff]
  server <-->|NDJSON / stderr / scope| ext[別プロセスの拡張]
  desktop[デスクトップ処理・local UI] <--> server
  desktop --> web[隔離された遠隔 Vue 表示]
  desktop --> media[録音・画面取得・OS 読み上げ]
  desktop --> python[Python 音声合成]
```

これは現行の責任関係の図で、Rust crate/プロセス構成の決定ではない（根拠 F3〜F8）。
HTTP/WS だけを Rust 化しても Mirror・PTY・保存・拡張制御・メディアの責任は残る。
サーバには opusscript/werift の依存もあるため、WebRTC/音声/リモートデスクトップを対象外と誤読しない。
根拠: `packages/server/package.json` の dependencies、既存 `docs/remote-desktop.md`。
OS 固有 helper の維持/置換はまだ未決定。ユーザー指定の Python 合成維持と、その他 helper の言語を混同しない。

## 実現性 / リスク

以下は公式 API に基づく**候補の調査**。採用、コンパイル、互換性、実機動作、性能は未検証。
参照日は調査日。version は閲覧時の docs.rs 表示で、design/coding では版を固定する。

| 領域 | 確認できた提供機能 | 実装前に確かめること |
|---|---|---|
| HTTP/WS | [axum 0.8.9](https://docs.rs/axum/latest/axum/extract/ws/index.html) は upgrade と送受信分離を提供 | F3 の認証/エラー/購読順、binary、遅い接続の逆圧 |
| PTY | [portable-pty 0.9.0](https://docs.rs/portable-pty/latest/portable_pty/) は OS 横断の spawn/read/write/resize の起点になる | 既存 fd adoption、Windows ConPTY/Kitty keyboard、子孫停止、handoff |
| 端末コア候補1 | [alacritty_terminal 0.26.0](https://docs.rs/alacritty_terminal/latest/alacritty_terminal/) は Grid/Term/vte を公開 | xterm snapshot 互換、通常履歴/代替画面、Unicode 幅、OSC/問い合わせ応答 |
| 端末コア候補2 | [vt100 0.18.1](https://docs.rs/vt100/latest/vt100/) はメモリ上の画面と formatted/diff 出力を提供 | 上記と同じ比較。formatted 出力が xterm serialize と同じとは未確認 |
| native UI 候補 | [Slint 1.18.1 Window](https://docs.rs/slint/latest/slint/struct.Window.html) は表示/非表示、位置/サイズ、scale、window handle を公開 | 透過・非活性・クリック透過・IME・読み上げ支援・複数 DPI・WebView との loop 統合 |
| WebView 候補 | [wry 0.57.2](https://docs.rs/wry/latest/wry/) は OS WebView と window/event loop を接続 | Windows/macOS/Linux の権限、cookie、clipboard、全 terminal 操作、close 後のプロセス寿命 |

Wry は Linux の X11/Wayland 両対応に GTK container を推奨し、`build_as_child` の Linux 対応は X11 のみと記載する。
単純に native window handle を渡せば全 OS で埋込できるという前提は置けない。
同一プロセス統合と、必要時に別プロセスの WebView host を起動する方式を design で比較する。
後者も close 時の helper/runtime 終了と、cookie/認証の保全を実測しなければ削減量は分からない。
根拠: [Wry Platform Considerations / Child webviews](https://docs.rs/wry/latest/wry/)。

この環境には cargo/rustc が PATH 上になく、通常の Rust ツールチェーンも未確認。
今回行ったのは現行 Node コーデックの観測と資料確認であり、Rust build/smoke は未実施。
根拠: [source-manifest.json](evidence/source-manifest.json) の tools。
必要なツールチェーンと OS 実機を確保し、最初の独立した実現性 work で上記を検証する。

## UI の規範との照合

| パターン/一次資料 | 開く・確定・取消 | キーボード・フォーカス | この移行への適用案 |
|---|---|---|---|
| [WAI-ARIA APG Modal Dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) | 明示操作で開く。Escape/閉じる。確定は内容次第 | 内部へ初期 focus、Tab 循環、閉じたら呼出元へ戻すのが基本 | 承認等の modal に限定。常駐会話/通知を modal 化しない |
| [Windows ContentDialog](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/dialogs-and-flyouts/dialogs) | Primary/Secondary と安全な Close/Cancel。操作を具体的な文言で示す | 既定ボタンは Enter に応答し、Enter を扱う入力部品が focus 中ならそちらを優先。内容に focusable 部品がなければ既定ボタンへ初期 focus | 破壊的操作の確認に参考。設定全体に Save/Cancel を強制する根拠にはしない |
| [WAI-ARIA APG Alert](https://www.w3.org/WAI/ARIA/apg/patterns/alert/) | 動的な知らせ。確定/取消の操作自体は定義しない | 通知で keyboard focus を変えない | 現行 showInactive と整合。対象を開く操作だけを明示的な focus 移動にする |

APG は Web の規範であり、そのまま Rust toolkit の実装済み機能という意味ではない。
現行非 modal の意図を優先する理由は、外部アプリ/エージェントでの作業を妨げないため（F8、AC-I4）。
通知消失時間、閉じた窓の focus 復帰、透過部ヒットテスト、IME、設定失敗時の再試行は実機検証項目にする。
設定の確定/取消については F9 の自動保存を基準に design で具体化する。

## 実装アンカー

以下の相対パスは F1 の参照元 root に対するもの。変更時は manifest の hash と再照合する。

| ID | 起点（ファイル:行 / symbol） | 担当する契約 |
|---|---|---|
| A1 | `packages/protocol/src/frames.ts:66` `decodeFrame` | binary、エラー、UTF-8 |
| A2 | `packages/protocol/src/extension.ts:10` | 拡張の schema/制限 |
| A3 | `packages/server/src/ws/WsServerWs.ts:124` | upgrade 認証/Origin/接続先 |
| A4 | `packages/server/src/persist/SessionFile.ts:173` `SessionFileDataSchema` | 保存 defaults/不正部分の扱い |
| A5 | `packages/server/src/persist/atomicFile.ts` | backup/atomic 保存 |
| A6 | `packages/server/src/terminal/Mirror.ts:35` `Mirror` | 端末状態 API、serialize、問い合わせ |
| A7 | `packages/tui/src/term/PaneTerminal.ts:53` | TUI reset/表示・応答の責任分離 |
| A8 | `packages/server/src/pty/NodePtyBackend.ts:7` | spawn/adopt/ConPTY DLL |
| A9 | `packages/server/src/handoff/HandoffManifest.ts:8` / `handoff/preflight.ts:8` | Unix handoff と preflight |
| A10 | `packages/server/src/pty/WorkerPtyBackend.ts` / `packages/server/src/main.ts:38` | Windows supervisor/worker |
| A11 | `packages/server/src/extensions/lineReader.ts:4` | bounded 行分割/UTF-8 |
| A12 | `packages/server/src/extensions/ExtensionProcess.ts:380` / `:699` | 送信逆圧/停止 |
| A13 | `packages/server/src/extensions/extensionLaunch.ts:22` | command/env/PATH/子孫停止 |
| A14 | `packages/client-core/src/node/pluginPackage.ts:60` / `:343` | pack/install/整合性/起動 command |
| A15 | `packages/desktop-assistant/src/main.ts:418` / `:899` | local native 化対象/remote 隔離 |
| A16 | `packages/desktop-assistant/assets/settings.js:60` | 自動保存/競合防止 |
| A17 | `packages/desktop-assistant/assets/recording.js:84` / `capture.js:26` / `tools.js:138` | 録音/取得/OS 音声 |
| A18 | `packages/desktop-assistant/src/security.ts:63` | role ごとの IPC 許可 |
| A19 | 全 RPC/HTTP/CLI/保存物の網羅表（未特定） | 各 package/docs を対応付ける最初の work が必要 |
| A20 | Rust の端末/native/WebView/メディア adapter（未特定） | 未実装。候補 API を現在の実装と混同しない |

## 実装時の注意

- 稼働 state-dir、socket、port、認証情報を比較用サーバで共有しない。同じ PTY の二重所有を避ける（AGENTS.md）。
- Rust の無制限 channel/全出力 Vec 化で F7 の制限を失わない。部分書込・stdout flush・EOF・子孫停止を失敗経路まで検証する。
- `.mjs` パッケージの整合性/承認キーを維持し、native 実行権限の付与対象を限定する。Node 探索を CLI 自身と分離する（F6）。
- serde の `Option` への単純置換で省略/null/default/部分不正の扱いを変えない（F3/F5）。
- UI を閉じる操作とサーバの agent/PTY 停止を混同しない。remote HTML に local 権限を公開しない（F8）。
- 静的資料上の提供 API と、対象 OS/IME/terminal 機能を実測して維持できたことを分けて記録する。

## design への申し送り

### まず確定する判断

1. 初回 Node→Rust 移行を計画停止で行えるか。回答未着の場合は design の未決事項として残し、無停止対応を不要と決めない（AC15）。
2. F9 を踏まえ、設定は自動保存を維持するか。AC-I2/I3 の「取消」は未確定値に限る等、現行との意味を明確化する。
3. 対象 OS/機能と helper の維持境界、候補ライブラリの版/配布条件、実機環境を定める（AC13）。
4. 数値予算は baseline の再測定とセットで定める。現行の単発観測を合格値にせず、未設定のまま coding を開始しない（N5/AC14）。

### 性能比較の提案（未承認、結果ではない）

| シナリオ | 固定する条件 | 指標/対象 |
|---|---|---|
| server/TUI idle | 同じ pane 数、サイズ、scrollback、state、watch、接続数。拡張有無を別計測 | プロセス群 PSS/RSS、1コア基準 CPU、thread/handle 数 |
| 端末負荷/再接続 | hash を固定した ANSI 入力、同じ throughput/resize、通常/代替画面、クライアント数 | 入力→表示 p50/p95、snapshot 時間、最大キュー、CPU/メモリ |
| 拡張 | Node 版を固定、同じ project roots と活動。無効時/有効時を区別 | host と拡張の CPU/メモリを分離、起動/停止/流量 |
| desktop | 立ち絵のみ、会話、録音、WebView 開閉後を個別に測る | WS/private bytes、CPU、cold/warm 起動、表示遅延、close 後 process 数 |

提案する採取手順は warmup 60秒、180秒の1秒間隔サンプルを各条件3回。
最小/標準/多 pane の具体数と入力 fixture は design で固定する。
Windows では renderer/helper/GPU を含む対象 process tree を保存し、WS と private bytes を併記する。
Node 拡張/Python を残すため、移行対象だけの改善と製品全体の改善を両方提示する。
目標 PSS/CPU、起動上限、p95 退行許容値の数値は**未確定**。同条件 baseline 後、design 承認時に合意する。

### 小さな work への分割案（未採用）

| 順序 | 独立した成果物 | 主な AC | 次へ進む条件/切戻し |
|---|---|---|---|
| P0a | 現行契約/機能対応表、比較 fixture、現行 baseline 再測定（Rust 製品コードなし） | AC3/5/13/14/16 の検証準備 | 全体 design 承認前に比較条件と数値予算を合意。隔離環境で実施 |
| P0b | 端末/PTY/native 表示の Rust 実現性検証 | AC5/13/16 の成立確認 | P0a 後、専用 work の設計/予算/範囲承認後に実装。未成立なら候補再検討 |
| P1 | Rust 拡張の配布仕様と最小実行系、Node 解決/既存拡張の回帰 | AC6/7/8/9 | 隔離 state で導入/停止/失敗/承認。旧パッケージ/host で切戻せる |
| P2 | server の protocol/状態/保存/PTY を小領域に分けて移植 | AC1/2/3/5/8/15 | fixture/E2E/更新失敗の検証。旧 state のコピーから比較し、稼働切替は別判断 |
| P3 | sodactl/TUI の領域別移植 | AC4/5/17 | 新旧 server/client 組合せと terminal 操作を確認、旧 CLI/TUI を保持 |
| P4 | desktop 処理と native UI、必要時 WebView、メディア | AC10/11/12/I1〜I5 | OS 実機・権限・IME・録音取消・WebView 終了と性能を確認 |
| P5 | 統合性能、移行/切戻し、配布文書 | AC13〜17 と全体 AC | 本物の smoke、関係テスト、独立レビュー、明示的な稼働適用判断 |

P0b も検証テーマごとの小 work にし、P1/P2/P4 の個々の範囲は design/architecture でさらに分ける。
これは実装順の提案であり、全 AC の完了や新旧混在運用の成立を主張しない。
P1 の配布仕様検証と Rust server への移植は依存を分け、旧 host の無断変更を前提にしない。
全体設計後は責任境界が多いため architecture 工程を推奨する。
本 work の次は設計承認であり、まだ全製品の tasks/coding へ進まない。

## 調査の検証記録

- 主エージェントが現行ソースと公式 API を直接照合。一次資料検証は委譲していない。
- 独立した内部一貫性点検を実施。should 1件（baseline/予算確定と試作の順序）を P0a/P0b の分割で反映。
- 現行コーデック8ケース採取、26ソースファイル hash 固定。Rust 製品のテスト/build/smoke は未実施。
- `scripts/aidev verify --strict` / `doctor` は成功。`smokeCommand: none` は文書工程限定であり製品の検証済みを意味しない。
