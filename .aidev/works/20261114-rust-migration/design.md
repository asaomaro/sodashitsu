# 仕様: Sodashitsu の Rust 段階移行

状態: autonomous 承認。独立した内部一貫性点検は指摘0件。
この文書は全体仕様。全機能を1つの coding work にせず、下記の段階を個別 work として実装する。
全体 AC は実装完了まで未完了のまま保つ。設計承認は稼働切替の許可ではない。

## 概要

Rust へサーバ・CLI/TUI・デスクトップ処理を移し、Vue と Node.js 拡張、Python 音声合成を維持する。
利用者の操作と通信契約を基準に、外側の adapter を先に作り、状態/端末コアを差し替える。
常駐ネイティブ UI と、操舵室/エージェント/プラグイン UI の必要時 WebView host を分離する。
先に互換契約と性能条件を固定し、失敗した領域だけ旧版へ戻せる配布単位にする。

## 設計方針

1. **状態所有者を増やさない**。workspace/tab/pane/agent の正本は server の domain state。
   Vue/TUI/desktop はクライアントであり、同じ PTY を二つの server が制御しない。
2. **wire-first の段階移行**。既存 TypeScript 型を Rust の都合で変換せず、観測された入出力から fixture を作る。
   transport、schema validation、domain、PTY/OS、保存を分離する。
3. **端末コアを独立評価**。`TerminalState` adapter へ既存 Mirror と同等の API を集約する。
   第1候補は alacritty_terminal、比較候補は vt100。snapshot/問い合わせ等に不成立があれば採用を確定しない。
   簡易 parser の機能不足を Vue 側の変更で隠さない。
4. **既存拡張は Node のまま**。拡張ランタイムへ JS エンジンを組み込まない。
   Rust 実行ファイルも同じ NDJSON プロトコルに接続する。パッケージ形式のみ後方互換に拡張する。
5. **native UI と WebView host は別プロセス**。native UI 第1候補は Slint、WebView host は wry+tao。
   WebView host は必要時に起動し、最後の窓が閉じたら終了する。GTK と native UI の event loop を同居させない。
   生の wry+tao を選ぶ理由は、窓生成・認証隔離・終了条件を host へ限定できるため。
   Tauri へ変更してもこのプロセス境界は維持できるが、現時点では追加 framework を採用しない。
6. **実現性の失敗を許す境界**。上記候補は限定 work の採用試験を条件とする。
   toolkit の変更は adapter 内へ閉じる。UI/端末の機能削減や Python/Node の書換えは自動承認しない。
7. **OS helper は adapter 境界へ置く**。Rust から OS API を呼ぶ処理を基本とし、既存 C#/Swift 等の helper は
   置換の検証が済むまで移行中の依存として明記する。残存 helper を「Rust 移行完了」に算入しない。

採らない案: 全面一括書換、Rust server が旧 Node server を常時裏で動かして完成扱いする方式、
常駐 WebView に会話/設定を残して native 化完了とする方式、Node→Bun/QuickJS/Boa の同時変更。

## 対象範囲

新規リポジトリ内で以下を段階的に追加する。これは予定パスであり、現時点の実装済み一覧ではない。

| 予定領域 | 責務 | 最初の着地単位 |
|---|---|---|
| `crates/protocol` | binary/JSON envelope、制限、契約 fixture の読書き | binary codec と oracle 比較 |
| `crates/domain` | UUID、状態遷移、所有権、event ordering | workspace/tab/pane の限定操作 |
| `crates/server` | HTTP/WS、認証、surface routing、各 service の組立 | 認証/hello/read-only から段階追加 |
| `crates/terminal` | parser/mirror、snapshot、履歴、問い合わせ | コア比較・互換 adapter |
| `crates/pty` | spawn、read/write/resize、終了、OS broker | OS ごとの PTY 実現性 |
| `crates/persist` | schema1、atomic/backup、移行コピー | 保存契約の読込/往復 |
| `crates/extension-host` | spawn、承認、scope、NDJSON、制限 | 行 codec、次に process supervisor |
| `crates/plugin-package` | manifest1/2、整合性、target 選択、Node 探索 | inert pack/inspect/install |
| `crates/sodactl` / `crates/tui` | CLI JSON/終了コード、TUI 描画/入力 | read-only CLI、次に端末操作 |
| `crates/desktop-core` / `crates/desktop-ui` | 接続、会話、通知/設定、native 表示、権限 | 立ち絵/会話から OS ごとに移植 |
| `crates/webview-host` | 遠隔 Vue 専用窓、cookie/遷移/clipboard 隔離 | 起動/close/再接続・IME 等の試験 |
| `crates/media` | 録音、取得、OS 音声、Python 合成 client | 取消可能な1操作ずつ |
| `tools/compat` / `tools/perf` / `fixtures` | 旧実装 oracle、再現 workload、比較 | fixture/環境 manifest の固定 |
| `docs/migration` | OS/機能表、移行/切戻し、依存/検証結果 | 未検証も含む台帳 |

現行 repo の改変・実利用 state の書換え・既存 pane への入力・実利用 server の停止は対象外。
Vue の写しを必要とするときは commit/hash を固定して無改変で配置し、検証済みの成果物だけ配布する。

## 依拠する既存の事実

参照 root は `/workspaces/sodashitsu-main-live-assistant-agents`。
HEAD `176b20258b2082fa92b70abebc07e08e3023caef`。26ファイルの hash は `evidence/source-manifest.json`。
ソースと稼働 dist の一致は未確認。下記は研究工程で主エージェントが確認した出所である。

- E1: binary の型/長さ/LE/UTF-8 と decode エラー — `packages/protocol/src/frames.ts:1`, `decodeFrame:66`。
  実行した8ケースは `evidence/protocol-fixtures.json`。
- E2: server の Mirror は状態/問い合わせ/serialize を持つ — `packages/server/src/terminal/Mirror.ts:35`, `:107`, `:195`, `:247`。
  TUI は応答を送らない — `packages/tui/src/term/PaneTerminal.ts:53`。
- E3: 保存 schema1、default/部分破損の扱い — `packages/server/src/persist/SessionFile.ts:173`, `FsSessionFile.load:196`。
  通常復元は新しいシェル — 同 `:8`。atomic/backup は `packages/server/src/persist/atomicFile.ts`。
- E4: Unix fd adoption と Windows supervisor が別経路 — `packages/server/src/pty/NodePtyBackend.ts:7`, `:29`,
  `packages/server/src/handoff/HandoffManifest.ts:8`, `handoff/preflight.ts:8`, `packages/server/src/main.ts:38`。
- E5: WS gate の順序/認証/中継 — `packages/server/src/ws/WsServerWs.ts:124`, `:168`。
- E6: NDJSON の制限/UTF-8/送信/停止 — `packages/protocol/src/extension.ts:10`,
  `packages/server/src/extensions/lineReader.ts:4`, `ExtensionProcess.ts:380`, `:699`, `extensionLaunch.ts:22`。
- E7: manifest1 は `.mjs`、0600展開、Node 探索の違い — `packages/client-core/src/node/pluginPackage.ts:60`, `:343`, `:357`。
- E8: native 化対象の非活性表示、remote partition/preload 隔離 — `packages/desktop-assistant/src/main.ts:253`, `:418`, `:533`, `:899`。
  plugin view も openPanel 経由 — 同 `:1351`。
- E9: 設定は change/Enter の項目ごとの直列自動保存 — `packages/desktop-assistant/assets/settings.js:60`〜`:108`。
- E10: 録音/画面取得/OS 音声 — `packages/desktop-assistant/assets/recording.js:84`, `capture.js:26`, `tools.js:138`。
  権限の role gate は `packages/desktop-assistant/src/security.ts:63`。
- E11: 既存機能の入口は元 repo `AGENTS.md` の docs 索引。特に `docs/sodactl.md`, `docs/tui-parity.md`,
  `docs/extensions.md`, `docs/plugin-packages.md`, `docs/agent-conversation.md`, `docs/remote-desktop.md`。
  全 API/保存ファイル/CLI の網羅対応表は未作成で、W0 の成果物にする。
- E12: 初回資源実測と制約 — `docs/migration/evidence/20261114/summary.json`, `report.factcheck.md`。
  Rust ビルド未実施/ツールなしは `evidence/source-manifest.json` の tools。
- E13: 候補ライブラリと UI 規範の一次資料 — `research.md`「実現性 / リスク」「UI の規範との照合」。
  公式 API があることと、対象 OS の実機成立は区別する。

## インターフェース / データ構造

### 通信契約と fixture

外部 envelope は既存 protocol の型/validation/実測に合わせる。新しい独自 JSON-RPC 規約を導入しない。
契約台帳は1行に `id, transport, method_or_path, source, request_fixture, response_fixture,
error_fixtures, events, auth_scope, owner, os, stage, status` を持つ。
`status` は `unmapped / captured / implemented / verified / blocked`。
元から未検証のものを `verified` にしない。schema 型の推測で行を埋めない。

fixture には `schemaVersion:1, sourceCommit, sourceFileSha256, oracleRuntime, caseId,
request, expected, normalization, limitations` を保持する。
ID/時刻を正規化する場合も、UUID の同一性/対応/イベント順を落とさず、許可した項目だけ置換する。
認証情報、利用者の実際の会話、pane 出力を無加工で保存しない。
binary は hex/byte 列で照合する。F3 の TextDecoder の置換挙動は codec の互換層に閉じる。

`TerminalState` の予定 API:

```text
write(bytes) -> drain/completion
resize(cols, rows)
snapshot(scrollback) -> {cols, rows, ansi}
history_ansi() -> ansi (normal buffer only; no restored modes/cursor)
plain_text() / bottom_lines(n) / last_logical_lines(n)
metadata() -> {title, cwd_hint, progress, input_modes}
take_responses() -> bounded stream of terminal reply bytes
```

byte→UTF-8 の分割復号は既存 terminal manager の挙動を台帳化してから固定する。
raw PTY bytes と文字列 snapshot の用途を混同しない。書込完了前に snapshot しない。
問い合わせへの応答は server の1箇所だけ。各 view が独自応答しない。

### PTY / 更新

```text
PtyBackend.spawn(spec) -> PtyHandle
PtyHandle.read / write / resize / shutdown / wait_exit
PtyLease = {paneId, generation, brokerId, processId, geometry}
UpdateState = Running | Preparing | Quiescing | Transferring | Resuming | RolledBack | Failed
```

Rust 配下の将来更新は安定した OS broker を境界とする。Unix fd adoption と Windows handle/broker の
実装は adapter を分ける。broker 接続は user-local IPC + nonce/version + OS peer 検証を持つ。
実装済み能力を capability として交渉し、未実装時は更新を明示的に拒否する。
Node→Rust 初回移行は計画停止方式を採用する（D9、利用者承認）。将来の Rust 更新とは分ける。

- 初回の採用経路: 新規受付停止→実行中作業の完了確認→旧 server の保存完了/静止を確認→停止→整合した state のコピー/backup→新 server 起動。
  稼働中に採ったコピーだけで移行せず、停止後の最終保存と整合させる。
  通常 session restore はプロセスを引き継がない旨を明示する。
- Node→Rust の無停止 fd/worker bridge は初回の必須範囲から外す。将来の Rust 更新能力の検証/拒否/切戻しは引き続き必要。

いずれも切替失敗時に二重所有しない。quiesce 前失敗は旧版が継続、受渡し後失敗は broker の ownership を確認して
一方だけへ戻す。保存ファイルの backup だけで動作中プロセスを復旧できるとは扱わない。

### 保存

初期の Rust 保存は既存 schema1 の意味を維持する。serde 型の derive だけで互換性を判断しない。
欠落/null/不正型/default/unknown field/部分不正の fixture と、旧 TS での再読込を検証する。
更新は同じ filesystem の temp 書込→flush/必要な sync→atomic replace→backup の順序を OS ごとに実装する。
既存の順序/障害時契約は E3 の読込/書込試験から固定する。既存状態を直接変換せずコピー上で往復する。
旧版が読めない形式を導入するときは別 schema と変換 journal、旧形式の未変更 backup を必須にする。

### 拡張ランタイム

NDJSON は version1 を維持。stdin/stdout の片方向ごとに bounded queue と bytes/line 上限を設ける。
protocol stdout と stderr log を分ける。UTF-8、CRLF、空行、EOF、不完全行、bad line の連続回数を再現する。
既存定数は E6 を唯一の入口として移し、4 MiB/50req毎秒/512行/8 MiB等を無断変更しない。
runId で世代を分け、停止した process の遅延応答を次の run へ適用しない。
停止は stdin/合図/子孫停止/猶予/強制終了/回収を OS adapter が担当し、実 process で確認する。

設定済み `command` は既存 shell 方式を互換動作として維持する。
新しい package の native entry は引数配列で起動し、シェルによる再解釈を避ける。
Node の解決は設定した絶対パスを優先し、未指定時は現行の user/project の探索条件を維持する resolver に任せる。
Rust CLI の実行パスは Node パスとして使わない。解決結果と version を診断できるようにする。

### native 拡張パッケージ

既存 manifest1 の読込/pack/install は変更せず、native は manifest2 を追加する。
未対応の旧 host が明確に拒否できるよう、schemaVersion を1に偽装しない。

```json
{
  "schemaVersion": 2,
  "id": "example",
  "version": "1.0.0",
  "name": "Example",
  "description": "native extension",
  "entry": {
    "kind": "native",
    "targets": {"x86_64-unknown-linux-musl": "bin/linux-x64/example"}
  },
  "files": ["bin/linux-x64/example"],
  "allow": []
}
```

- target key は Rust target triple。OS/CPU/libc/ABI が一致した明示 target だけ選ぶ。
  unsupported target は起動せず、実際の target と導入済み target を返す。ダウンロード/ビルドへの自動 fallback はしない。
- 非 native JS は manifest1 を使い続ける。言語ごとの共通 SDK は導入しない。
- bundle2 は binary payload と manifest の双方を digest の対象にする。digest を過去の承認へ流用しない。
- install 中は実行しない。導入は無効状態、承認後だけ起動。symlink/絶対パス/`..`/重複/大小文字衝突を拒否する。
- native 上限は1実行ファイル64 MiB、bundle2 256 MiB、files128。
  manifest1 は従来の8 MiB/32 MiBを維持する。全ファイルを一度にメモリへ展開せず、上限検査付きの一時領域へ書く。
- POSIX は選択可能な native entry だけ0700、その他0600、directory0700。
  Windows はユーザー限定 ACL とパス/置換検証を行う。インストール用 hook/任意 chmod 指定は認めない。
- 複数 target の署名/配布、macOS notarization、Windows の識別/署名条件は配布 work で実機確認する。
  検証前の native package を全 OS 対応と表示しない。

### デスクトップ内部境界

`desktop-core` が接続/設定/会話/権限/メディア操作の世代を所有する。
`desktop-ui` は native view と入力イベント、`webview-host` は遠隔 Vue のみを扱う。
内部 IPC は version と requestId、上限、session/run の世代を持つ user-local transport。
認証 token を command line に置かず、spawn 時の限定 pipe 経由で渡す。
remote document には native 設定/ファイル API を公開せず、必要な操作を許可リストと対象チェックで処理する。

WebView host は server origin ごとに profile を分け、local UI とは cookie/権限を共有しない。
通常 close は window/view の終了だけ。server agent/PTY を stop しない。
最後の窓を閉じたら host を終了し、5秒以内にその host が所有する window/helper の終了を確認する。
OS runtime の共有 process が残る場合は、所有関係と資源量を記録し、全 runtime 終了と誤表示しない。
同一 origin の再表示時は profile の cookie と pane/instance ID で再接続する。

## 振る舞いの詳細

### 状態・イベント・切断

domain mutation は入力検証→権限/所有権→domain transaction→必要な保存→応答/通知の契約順で実行する。
「必ず応答後にイベント」等の新規一律ルールは足さず、E1/E5/E11 の既存メソッド単位の順序を再現する。
WS 再接続は hello/snapshot/watch の契約に従い、古い購読/入力所有権を清算する。
遅いクライアントのキューを無制限にせず、再 snapshot /切断等の現行挙動を契約台帳へ記載する。
UUID は新規作成時だけ生成し、復元/bridge/再接続で作り直さない。表示名は先頭8文字、CLI prefix は4文字以上の一意な一致。

### UI の操作・focus・取消

| 起点/操作 | 確定・取消・失敗 | focus / server への影響 |
|---|---|---|
| 立ち絵/トレイから会話を開く | 同じ会話/draft を表示。接続待ちは送信 disabled | 明示操作かつ前面設定なら入力へ。非前面設定なら非活性表示 |
| 通知が届く | native 通知を表示。クリックで対象 instance の窓へ | 自動表示では focus を奪わない。対象確認失敗は通知上に理由を示す |
| 会話を送信 | ボタンで送信。失敗時 draft 維持。接続/対象の世代が変われば再確認 | IME composition 中の Enter は送信しない。キー/貼付を背後の端末へ流さない |
| 会話を閉じる/Escape | draft 維持で非表示 | agent/PTY は継続。明示的 modal の場合だけ安全な呼出元へ戻す |
| 設定を変更/change・Enter | 項目検証後、変更 patch だけを直列自動保存 | 最新設定に patch を適用。他窓の変更を戻さない |
| 設定の無効 draft/失敗 | 無効値は保存しない。失敗を表示し再試行可能 | 保存済み値を Escape/閉じるで rollback しない。AC-I2/I3 の取消は未確定値に限る |
| 録音/画面取得を開始 | 世代付き lease を取得し、OS 権限を要求 | 拒否時は開始しない。他画面/対象変更時の継続を暗黙承認しない |
| 録音/取得を取消/閉じる | lease 失効、track/デバイスを停止、未送信結果破棄 | 古い完了イベントは表示/送信しない。取消完了後に OS リソースが残らない |
| agent/操舵室窓を閉じる | WebView host の終了条件を評価 | PTY は停止しない。再表示で同じ対象へ戻る |

会話の既存 keyboard shortcut は機能表で確定し、移植で Enter 送信を勝手に追加しない。
Tab 順/読み上げ名/日本語 IME は toolkit 任せで完了とせず実機で確認する。
modal 承認は APG の初期 focus/Tab 循環/Escape/呼出元復帰を基準とする。
非 modal 会話と自動通知に modal の focus 制約を適用しない（research「UI の規範との照合」）。
透過領域と操作領域の hit test、複数 monitor の scale/座標変換を OS adapter に集約する。

### メディア

録音/取得/文字起こし/OCR/再生は `Idle→Acquiring→Running→Completing→Done` と
`Cancelling→Cancelled` / `Failed` を持つ。各操作に request/target 世代を付与する。
録音は既存の25 MiB/300秒を維持し、server 側の受信 codec と一致する形式へ encode する。
OS 音声は OS API の adapter、Python 合成は既存の service client とし、録音 API と分離する。
取得権限・対象・設定が変わった後の結果は再確認なく送信しない。停止/失敗時は lease/device/temp を回収する。

## ドメイン固有の考慮

- 対象は agent 実行基盤。実 agent の起動/停止を負荷 generator にせず、固定シェル/fixture を使う。
- ask/display、schedule、graph、usage、remote-work、plugin CLI、remote desktop、machine bridge、voice/assistant は
  E11 の機能一覧に対応させ、端末以外のサービスを migration 完了から漏らさない。
- 特権のない pane.sock、project 拡張承認、Origin/Host、helper role の境界を引き継ぐ。別プロセスを sandbox と表示しない。
- UI の見た目が同じでも画像/clipboard/IME/ドロップ/質問フォーム/隔離 HTML の操作を E2E/実機で確認する。
- OS 対象: Linux は server/CLI/TUI/native UI/WebView、WSL は server/CLI/TUI と Windows desktop 連携、
  Windows は native server/CLI/TUI/desktop、macOS は同じ機能範囲を最終目標とする。
  WSLg 表示は追加の組合せ検証。各 OS の未検証は未検証とし、他 OS の成功で代用しない。
- remote desktop の動画/音声/clipboard/解像度/権限、WebRTC と codec も専用 adapter work の対象に含める。

## 性能予算 / 比較方法

以下は autonomous の設計判断として設定する**合格目標**であり、測定済みの削減率・将来予測ではない。
初回観測は E12、追加の隔離計測は evidence の baseline-server-*.json。
追加計測は1 pane/server の予備測定で、他シナリオへ外挿しない。
3回の中央値は PSS 141.49 MiB、RSS 185.44 MiB、CPU 2.05%（1コア100%）。warmup5秒/計測30秒。
TUI/browser/拡張なしであり、formal 比較の baseline の代わりにはしない（`evidence/baseline-summary.json`）。
B は同じ OS/機種/電源/ソフトウェア/入力条件における現行版3回の中央値、R は Rust 版3回の中央値。
比較元 commit、dist hash、Node version、OS runtime、CPU、設定を manifest に残す。

| 対象 | 数値予算 |
|---|---|
| server + TUI（拡張/Python/agent を除く） | idle/terminal load の PSS 合計 R≤0.70B。Windows は private bytes で同じ比率 |
| server + TUI の idle CPU | R≤max(0.80B, 0.5%)。1コア100% |
| terminal load の CPU | 同じ処理量で R≤B。キューに未処理を残して終了しない |
| native desktop 待機（立ち絵のみ、WebViewなし） | private bytes R≤0.50B、WS R≤0.60B（Windows）。他 OS は PSS R≤0.60B |
| desktop 待機 CPU | R≤max(0.80B, 0.5%) |
| 製品全体（維持する Node/Python を含む） | 同じ有効機能で memory/CPU R≤1.05B。基盤の改善と別に報告 |
| 入力→表示、snapshot、RPC の p95 | R≤max(1.10B, B+5ms) |
| cold/warm 起動の p95 | R≤max(1.10B, B+50ms) |
| WebView close | 自身の host は5秒以内に終了。PTY/agent 継続、再接続成功 |
| 安定性 | 30分一定負荷後、最後の5分の memory 中央値≤最初の安定5分の1.05倍。増加があれば heap/queue の帰属を調査 |

標準比較条件: pane 数1/9/32、各132x43、scrollback5000、同じ接続数/拡張設定。
idle は60秒 warmup+180秒1秒サンプルを3回。
load は hash 固定の ANSI corpus 1 MiB を64 KiB毎秒で再生し、問い合わせ応答/resize/再接続を含む別ケースも設ける。
初期の軽い校正値で本比較を置換しない。startup/latency は各30回で p95 を採取する。
候補と比較元を交互に測り、同時に走らせて CPU を競合させない。
noise と外れ値/失敗を保存し、合格まで値を捨てて測り直さない。
機能差や OS 対象差があれば比較不成立として残す。

数値予算を緩める場合は、測定根拠と利用者への影響を decisions に残し、性能目的を弱める方針変更として確認する。
予備測定→上記予算確定→採用試験→段階実装→formal comparison の順で進める。

## エラー処理 / 異常系

| 異常 | 必要な挙動 |
|---|---|
| bad frame / invalid JSON / schema mismatch | 旧契約に従うエラー/切断。範囲外アクセスやpanicにしない |
| auth/Origin/scope/承認失効 | 起動/操作を拒否。拒否結果・ログに token/secret を出さない |
| 読込途中/破損/未知保存形式 | backup/旧コピーを保全し、部分不正と全体不正を旧契約どおりに分ける |
| PTY spawn/resize/write failure | 対象 pane の状態とエラーを通知。誤った pid の停止や自動的な別 cwd 起動をしない |
| extension long line / UTF-8 / flood / stall | E6 の制限と同じ待機/破棄/終了。bad line count の reset 条件も fixture へ |
| native target 不一致 / Node不在 | 実行せず診断。別 ABI や Rust CLI で代替起動しない |
| WebView crash/permission denied | native UI は継続。権限分離を保ち、再表示/再認証可能。PTY stop と連動しない |
| 録音取消と完了の競合 | 世代/lease を確認し、取消後の送信・再生を抑止。必ずデバイス停止 |
| update/rollback failure | ownership を記録し、二重起動せず明示停止。保存保全・計画停止/切戻しの検証未完了なら稼働切替を拒否 |

## 段階 / 独立 work / 検証

| work群 | 内容・依存 | 対象 AC | 切戻し境界 |
|---|---|---|---|
| W0 | 契約台帳、性能条件/予備 baseline、検証用 fixture。全 work の起点 | 3/4/5/13/14/16 の準備 | 読取/隔離生成物のみ |
| W1a | Rust workspace、binary codec/oracle、CLI inspect、限定 smoke。W0後 | 1/3/16 の部分 | 未接続の成果物を取り除ける |
| W1b | terminal/PTY 候補の OS 採用試験。W0/W1a後 | 5/13 | adapter を差替。互換差は閉じるまで進めない |
| W2a | NDJSON/制限/Node resolver | 6/8/9 | 既存 host と隔離比較 |
| W2b | native package2 pack/install/approval、Rust example | 7/8/9/17 | 旧パッケージ不変、新形式は無効のまま撤去可能 |
| W3a | domain/persist、auth/HTTP/WS read-only | 2/3/8 | state コピーを使い、旧形式保存を保持 |
| W3b | PTY/terminal と state mutation、再接続/所有権 | 1/2/3/5/15 | 同時所有禁止。未合格なら旧 server 継続 |
| W3c | agent/graph/usage/schedule/ask/display/workspace/remote の service ごとの移植 | 1/3/8/16 | service ごとの contract/E2E と配布 gate |
| W4 | CLI/TUI のコマンド群/表示群ごとの移植 | 4/5/17 | 旧 CLI/TUI を使用可能なまま保持 |
| W5a | native UI / desktop core。WebView host/メディアは別 work | 10/I1〜I5 | 旧 desktop package を保持 |
| W5b | wry host と Vue 操作互換 / OS permission | 11/I1/I4/I5 | profile コピーで検証、旧 client へ戻せる |
| W5c | 録音/取得/OCR/文字起こし/OS音声/Python 接続 | 10/12/I2 | 操作別 adapter。機能廃止で完了にしない |
| W6 | OS実機、formal perf、配布、初回移行/将来更新/切戻し | 13/14/15/16/17・全体 | 利用者の切替条件合意と実地 gate が必要 |

各行は1 PR の指定ではなく、数十ファイルを超えない独立 work 群へさらに分ける。
全体 work の tasks は工程管理と子 work の起票/受入に限定し、全 AC をこの work の coding 成功へ読み替えない。
最初に着地させる実装は W1a の binary codec と fixture 比較。実用 server 完成とは表示しない。

段階ごとに build/format/lint/unit/契約/関係 E2E、起動 smoke、独立レビューを行う。
タスク点検は状態/保存/terminal/権限/protocol 等に限定し、最後の cross と全体独立レビューを省略しない。
初回 Rust smoke は `sodactl compat frame-inspect` で外部 fixture を読み、実 binary の encode/decode と異常終了を確認する。
server 導入後は隔離 state/port で login→hello→workspace→subscribe→実 shell 入出力と既存 Vue browser 操作へ拡張する。
`smokeCommand: none` は文書工程の間だけ許可し、Rust 実装 work 開始時に本物の smoke を設定する。

## 受け入れ基準との対応

ここは設計上の対応であり、実装の合格記録ではない。

- AC1: 入力は利用者方針と E11。Rust crate/配布単位を W1〜W5 で実装し、残る Node/Python/helper/WebView を依存表に記載。完了は W6 の実物起動で判定。
- AC2: 入力は E3 の schema/保存 fixture。persist adapter、コピー上の往復と失敗注入、旧版再読込を W3a/W6 で検証。
- AC3: 入力は E1/E5/E11 と旧 Vue/client-core。台帳と golden、HTTP/WS/binary/auth/イベント順/所有権の契約を W0/W1a/W3 で実装・検証。
- AC4: 入力は E11 の sodactl/tui-parity/docs と CLI 実行結果。コマンド別に JSON/終了コード/操作を W4 で対応付ける。
- AC5: 入力は E2/E4 の API と ANSI/画像/Unicode/問い合わせの corpus。W1b/W3b/W4 の adapter 比較と新旧 snapshot 再現で判定。
- AC6: 入力は E6/E7 と既存 Node 拡張の無変更 package。W2a で resolver を Rust current_exe と分離し、補助 CLI/登録を実 process で検証。
- AC7: 入力は E7 の manifest1 と本設計の manifest2。W2b で target/権限/サイズ/整合性/旧 JS 回帰を実装する。
- AC8: 入力は E5/E6/E8/E10 の拒否条件。auth/scope/approval/role adapter と不許可 fixture を W2/W3/W5/W6 で検証。
- AC9: 入力は E6 の定数・lineReader・ExtensionProcess。W2a/W2b で境界値、分割/UTF-8、逆圧、flush/EOF/子孫終了を実 process で比較。
- AC10: 入力は E8/E9/E10 の local window/IPC/メディア。W5a/W5c で native 表示と機能表、取消・取得・素材操作を OS ごとに検証。
- AC11: 入力は E8 の remote partition/openPanel と既存 Vue terminal。W5b で貼付/drop/IME/ask/隔離/close後の寿命/PTY継続/再接続を実機検証。
- AC12: 入力は利用者の Python 維持指示と E10。W5c で既存音声 service client を維持し、合成/録音/OS音声を別 adapter として接続/停止を検証。
- AC13: 入力は research の OS 制約と E4/E8/E13。W1b/W5/W6 の対象 OS/feature 表に verified/blocked/unverified と実機条件を残す。
- AC14: 入力は E12 と隔離 baseline/corpus。上記数値予算を固定し、W0/W6 で同条件3回比較、起動/latency30回とプロセス群別の結果を保存。
- AC15: 入力は E3/E4 と計画停止を許容する利用者回答（D9）。Node→Rust/将来Rust更新/保存復旧を分け、W3b/W6 で ownership/失敗/切戻しを検証。停止/切戻し検証未完了なら稼働適用不可。
- AC16: 入力は AGENTS.md の分割/点検規約と本段階表。各 work で実 smoke/test/独立レビューを通し、全体台帳へ根拠を戻す。
- AC17: 入力は配布成果物、残存依存表、OS 実機結果。W2b/W4/W6 で導入・Node/Python・移行・切戻し・制約を docs 化。
- AC-I1: 入力は E8 の openBubble/openPanel と pane/instance ID。W5a/b で再表示時の同じ対象/会話復帰、窓 close 後の継続を検証。
- AC-I2: 入力は E9/E10。自動保存は検証済み patch だけ、取消は未確定 draft/録音取得に限定。W5a/c で保存済み値を戻さないことと OS リソース解放を確認。
- AC-I3: 入力は E9 の change/Enter、既存 shortcut/IME の操作採取。W5a/b で Tab/keyboard/IME、保存・未確定値取消を実機検証。新 shortcut は無断追加しない。
- AC-I4: 入力は E8 の showInactive/前面設定と research の UI 規範。W5a/b で他アプリ入力中の通知、明示 open/close/modal の focus を検証。
- AC-I5: 入力は E8 の透過窓/role/入力分離。W5a/b で hit test、key/wheel/paste、複数 DPI/monitor 座標を実機検証。

## 初回移行方針と進行可能な範囲

D9: 初回 Node→Rust は計画停止を許容する。実行中作業の完了確認、最終保存、停止後の整合コピー、復元/切戻しを検証して適用する。
この回答を、今すぐ稼働中 server を停止する指示とは扱わない。開発・比較は引き続き隔離環境で実施する。
数値予算は設計目標として自律決定した。性能改善の目的を弱める変更や既存機能の削除が必要になれば利用者に確認する。
