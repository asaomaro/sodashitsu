# 設計: Sodashitsu Rust の責任境界と段階導入

状態: autonomous 承認予定。独立点検 should 1件を修正。入力は承認済み design.md。

## アーキテクチャ概要

server は状態所有者、client は表示/入力、broker は OS 資源の寿命を担当する。
拡張の別プロセスと WebView の別プロセスは異なる境界であり、権限を共有しない。
以下は最終的な責任図で、全 crate を最初に空実装で作る指示ではない。

```mermaid
flowchart TB
  subgraph clients[利用者側]
    vue[既存 Vue]
    cli[sodactl / TUI]
    native[desktop native UI]
    core[desktop core / media adapters]
    web[必要時 WebView host]
    native --> core
    core -->|user-local限定IPC| web
  end
  vue <-->|HTTP / WS / binary| api[server transport / auth / surface]
  cli <--> api
  core <--> api
  web <-->|既存Vueの通信| api
  api --> domain[domain services / event ordering]
  domain --> persist[persist / schema / atomic backup]
  domain --> term[terminal state adapter]
  domain --> host[extension host / approval / scope]
  term <-->|bounded bytes / metadata| broker[OS PTY broker / lease]
  host <-->|NDJSON / stderr| exts[Node拡張 / Rust実行ファイル]
  core --> python[既存 Python 音声 service]
```

## コンポーネント / モジュール

依存の基本は `transport/UI → application service → domain → ports`。
具体的な OS/保存/terminal 実装は ports を実装して composition root から注入する。
protocol は transport とは独立し、network/process を自動起動しない。

| 責務 | 状態所有 | 依存/禁止する逆依存 |
|---|---|---|
| protocol | 無状態 codec/limits | std/serialization のみ。server/PTY/UI に依存しない |
| domain | workspace/tab/pane/agent、操作の世代、購読/入力所有権 | OS と UI の型を公開 API にしない |
| application services | agent/graph/usage/ask/display/schedule/workspace/remote 等 | domain と ports。services 間循環を避け shared domain へ寄せる |
| server | 接続/auth/session と route 組立 | client UI の状態を正本にしない |
| terminal | screen/scrollback/modes、応答待ち | PTY の生存権限を持たず、snapshot は parse drain を待つ |
| PTY broker | OS PTY/child/handle と ownership lease | domain 保存や remote cookie に依存しない |
| persist | 保存物の atomic/backup、schema adapter | live PTY を「復元」しない |
| extension host | scope、approval、runId、queues/restart | 汎用 JS VM を組み込まない。起動直前にも承認確認 |
| plugin-package | inert manifest/bundle/target/digest | pack/install 時は plugin を実行しない |
| desktop core | 接続/対象/設定 patch、メディア lease | native と remote HTML の権限を統合しない |
| desktop UI | native window/input/draft | server の agent 寿命を窓 close と連動させない |
| webview host | 遠隔 origin の window/profile | local 設定/ファイル API を remote に公開しない |
| media | OS 録音/画面取得/読み上げ、Python 接続 | 取消の世代/lease に従い、過去の完了で送信しない |

初回 W1a は `crates/protocol` と最小の `crates/sodactl` のみ。
テスト/測定のためだけの adapter は `tools/compat` に置き、公開 API を先取りしない。
実装していない crate は Cargo workspace に登録しない。

## インターフェース / データモデル

### 外部契約

JSON/HTTP/WS/binary/CLI は design の契約台帳と fixture が基準。
Rust 内部の型名を外部 enum/error へ漏らさない。adapter が既存の validation/default/error に変換する。
unknown field/null/欠落の扱いはメソッドごとに判定し、一律の厳格化を行わない。
各実体 ID は UUID、復元時の識別を保存する。表示 shortId と型として混ぜない。

### port

- `TerminalState`: design の write/drain/resize/snapshot/history/metadata/response API。
  response は server が PTY へ1回だけ送る。TUI の parser は response を生成しても送信経路を持たない。
- `PtyBackend`: spawn/read/write/resize/shutdown/wait と、能力交渉付きの lease/adopt。
  Unix と Windows の handle 表現は private。wire に生の pointer/未検証 fd を載せない。
- `StateRepository`: 旧形式読込、検証、backup/atomic commit。未対応 schema は書き換えない。
- `ExtensionLauncher`: legacy shell と native argv を区別し、resolved Node/target と起動承認の世代を記録。
- `MediaOperation`: request/target/settings 世代 + cancellation token、完了結果、所有 resource の close。
- `WebViewHostControl`: authenticated local channel、open/focus/close/status。起動時に server origin/許可を束縛。

これらは責任境界で、全シグネチャ/IPC wire の固定は各専用 work の design に限定する。
新しい外部公開 API が必要なら互換性と利用者影響を別判断にする。

### データ/資源の寿命

| データ/資源 | 正本と消去条件 |
|---|---|
| session 保存 | server/persist。旧保存コピーを残し、明示された正常 commit だけ更新 |
| pane/agent | server domain。client/window 消失で自動終了しない |
| PTY handle | broker。単一 lease、明示終了か更新受渡しで ownership 変更 |
| extension child | host の runId。scope/承認失効、停止、crash policy で終了 |
| WebView cookie | origin 別 user-private profile。host 終了で profile の認証を無断削除しない |
| UI draft | native UI/core の会話対象別。確定送信成功まで保持、対象が変われば誤送信しない |
| 自動保存 patch | core の順序付き queue。最新設定へ patch のみ適用、無効/失敗を保持表示 |
| 録音/取得 | media lease。取消/非表示/対象変更/失敗時に device を解放 |

## 処理フロー / シーケンス

### 通常入力と再接続

```mermaid
sequenceDiagram
  participant C as Vue/TUI
  participant S as server
  participant T as terminal state
  participant P as PTY broker
  C->>S: hello / subscribe / owner検証
  S->>T: drain + snapshot
  T-->>S: geometry / ANSI
  S-->>C: snapshot + 契約どおりの通知
  C->>S: binary INPUT
  S->>P: 権限検証済み bytes
  P-->>S: raw OUTPUT
  S->>T: parse
  T-->>S: terminal reply / metadata
  S->>P: reply (serverからだけ)
  S-->>C: binary OUTPUT
```

図は責任関係。個々の応答/イベント順は旧実装の fixture が決める。
再接続では古い接続の購読/owner を清算してから新しい contract に従う。

### 更新と初回切替

Node→Rust の初回切替は計画停止を採用する（D9、利用者承認）。broker 方式は Rust の将来更新の責任境界であり、
Node→Rust の既存 handle 引継ぎが実装済みという意味ではない。
W6 は計画停止・最終保存・停止後コピー・復元/切戻しの専用 work と障害試験がなければ進めない。
更新の `Preparing` で版/能力/保存読込を検査し、`Quiescing` で新規 mutation を止め、
`Transferring` で broker lease を一方へだけ移す。`Resuming` 成功までは旧 reader/writer を同時有効化しない。
rollback は保存と live handle を別々に確認する。

### WebView host

```mermaid
stateDiagram-v2
  [*] --> Stopped
  Stopped --> Starting: 明示的に遠隔窓を開く
  Starting --> Running: IPC認証/許可origin確認
  Starting --> Stopped: 起動失敗/取消
  Running --> Running: 同じhostで対象窓を開く
  Running --> Closing: 最後の窓close
  Running --> Recovering: crash (native UIは継続)
  Recovering --> Stopped: helper/IPC/lock回収を確認
  Recovering --> Blocked: 回収失敗
  Blocked --> Stopped: 所有資源の解放を確認
  Closing --> Stopped: 子/IPC回収 (5秒以内)
```

close/recover 中の open は古い host へ送らず、終了/回収を待って新しい世代で起動する。
Blocked では新 host を起動せず、診断と再試行を示す。旧 profile lock の解放・所有 child の回収が確認できるまで Stopped にしない。
profile lock を複数 host が同時所有しない。強制終了した場合は profile を修復/再認証できる導線を残す。
5秒上限には自分が所有する helper の確認を含め、OS の共有 runtime 終了とは区別する。

## 設計判断

- 小さな共有 library と adapter を選ぶ。全サービスを microservice 化しない。
  process 分離は extension、必要時 WebView、PTY の寿命維持に必要な境界へ限定する。
- HTTP/WS 第1候補は Tokio/axum、UI は Slint、WebView は wry+tao。
  バージョン/MSRV/feature/配布条件は採用試験 work で固定し、`latest` に依存したビルドにしない。
- terminal は alacritty_terminal の比較から始め、vt100 を対照にする。
  どちらも xterm serialize 全互換が保証されたとは扱わず、差は adapter で解消するか候補を再検討する。
- GUI resource は OS の event loop/thread 制約に従う。async task から直接 window を操作しない。
  bounded channel で UI thread に渡し、queue と cancellation を監視する。
- 暗黙の Node dependency を消すため、server Rust executable の場所と Node resolver を別管理する。
  既存 package の無変更利用を優先し、Node 探索/実行方法の無断変更を避ける。
- manifest2/native file 上限は design の数値を採用し、manifest1 の形式/上限を保つ。
- native UI と WebView の同一 process は event loop/権限/寿命が密結合になるため採らない。
  プロセス分離による常駐改善は formal 計測で判定し、事前には達成としない。

## tasks への申し送り

1. 全体 tasks は「全体契約を固定→小 work を作る→受入結果を戻す」の進行表にする。
   親の全 AC を子の部分成功でチェックしない。独立 work の requirements/design/検証は省略しない。
2. W0 の契約台帳は source と各 fixture の hash、status/owner/stage を記録する。
   自動抽出した候補と確認済み契約を分ける。候補数を API 完成率として表示しない。
3. W1a は binary codec と frame-inspect のみに限定。既存の8ケースを入力に、現行 codec の追加境界値を主エージェントが採取する。
   範囲を helper/terminal/server へ膨らませない。Rust ツールチェーンを用意し、本物の binary smoke を実行する。
4. W1b/W5 の OS 実機がなければ未検証として残す。OS 不可の黙認/機能廃止/性能予算緩和は利用者判断へ戻す。
5. 重要タスクの独立 taskcheck、最後の cross と独立 review、修正差分の再 review を残す。
6. reference repo と稼働 state は変更しない。state/port/cwd を隔離し、probe は自分の child だけを終了する。
7. 当面の着地は local feature branch への commit。remote が未設定なので公開先を新規作成しない。
   人間による最終レビューが未実施であることを報告する。
