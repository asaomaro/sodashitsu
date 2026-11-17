# タスク: current task SDK / 作者form / served browser

## 実装方針
受入基準の正典は親 `../requirements.md`「完了条件」（AC1〜AC7）と「相互作用の受け入れ基準」（AC-I1〜AC-I5）。各タスクのAC行はこのIDを参照し、検証行が本sliceで入力する操作と観測結果を示す。仕様は `../design.md`「UI / SDK」「受け入れ基準との対応」、構造は `../architecture.md`「コンポーネント」、実装アンカー出所は `../research.md` A6。
親design/architectureの03-sdk-browser scopeに固定する。review済み02-runtimeの実5methodsをconsumerへ結ぶ。root実装・一次source照合、重要protocol/状態taskcheck、cross/fresh finalと修正再review、各task local commit。子deliver/途中push無し。親統合testで全作者→実GUI→保存/PTYを受け入れるための結合入口もこの子で用意する。Node版の互換・移行・旧field aliasを作らない。

## 作業順序と依存関係
既存Core strict DTOとSession.callを再利用するRust helper、同契約のNode helper/type、両言語のstatic form作者、実browser結合入口と恒久smokeの順。T1/T2は独立だがrootが直列実装する。親の単層分割を増やさずscopeを再決定しない。

## リスク / 留意点
prepared/queued/committed/started/unknownと保存effectを混同しない。startedはOS spawn acknowledgementだけ。自動retry/自動poll/既存PTYへの入力無し、既知IDを保持し手動statusで解決する。確認したkind/path/server projectと新paneを利用者へ示し、送信中は重複受付しない。display current/versionとlocal generationで遅い結果が別instance/frameを更新しないようにする。autofocusしない。取消は未commit intentであり、生成済みpaneの削除/巻き戻しではない。

## テスト方針
SDKではstrict shape/UUID/kind/path/state/effect/cancel/nullable/budget/known IDとreply対応、caller値のbounded snapshot、unknownが一回だけ送信されることを実SDK Session/streamで検証する。単独fixture成功を実認可/PTYの代わりにしない。重要guardに一箇所変異→actual rebuild→named FAILED→exact byte/SHA復元、変異中は他edit/build/review無し。

browserは実Rust/Node作者→native Server/Controller→同session WebSocket grant/served Vue→private fake CLI native PTYで検証する。fake grant/成功reply/準備完了通知を捏造しない。fixture専用HOME/PATH/state/portをserver子processのenvへ渡し、実モデル/実credentials/稼働server/元repo/固定参照に触らない。既存harnessの全process.env書換えはしない。実DOMを見てnative control/Tab/Enter/Space/退出、focus/遅い結果、wheel/paste/既存PTY非漏洩を確認する。関連変更のscoped回帰とcommitted外部target恒久smokeを行い、全suiteの理由ない重複実行を避ける。

## タスク
- [x] T1: Rust SDKにcurrent 5methodsとstrict typed resultを追加する
  対象: research A6、architecture SDK、crates/extension-sdk/src/lib.rs／runtime.rs::Client／artifact.rsの既存helper構造、新規src/task.rs／tests/tasks.rs、Cargo.toml/lock、crates/tasksのcurrent DTO/codec/limits
  依存: なし
  AC: AC1, AC4, AC5, AC6, AC7
  検証: Core DTO再export、params16KiB/status32KiB、invalid state/nullable/追加key、prepareのkind/pathと既知ID結果の対応、CallOptions、actual Session streamで5methods/no automatic retry/unknown/unsupported/current errorを確認。actual provider/GUIはT4/親。protocolなのでtaskcheck対象。
- [x] T2: Node SDKに同じbounded helperとTypeScript公開型を追加する
  対象: research A6、packages/extension-sdk/src/index.mjs／session.mjs／json.mjs／artifact.mjs、新規src/task.mjs、index.d.ts、tests/tasks.test.mjs／types.test.mts
  依存: なし
  AC: AC1, AC4, AC5, AC6, AC7
  検証: 5methods/DTOの同契約、bounded cloneとaccessor/proxy拒否、厳格reply/result対応、無効値はtransport前拒否、OutcomeUnknown単送信/CallOptions、Node26標準codecと型check。Node24再実行をuniqueへ加算しない。protocolなのでtaskcheck対象。
- [x] T3: Rust/Node作者例に準備・確認・開始・取消・状態確認のstatic formを実装する
  対象: research A6、parent design UI/SDK、crates/extension-sdk/examples/app.rs／artifact.rs、packages/extension-sdk/examples/app.mjsのcurrent main/view解決と表示action、両examples/taskの新規実装、web/src/display-frame/static.ts／sanitize.ts／protocol.tsとFrameHost/FocusLeaseの既存接点、scripts/check_task_examples.py（新規）
  依存: T1, T2
  AC: AC1, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: own main/view/明示project、選択kind/pathと起動先確認、未確定取消非起動、開始単送信/手動status、known ID維持、busy/unknown/失効を成功にしない、display/version/generationとlate reply、native labels/controls/no autofocus。実SDK例processのstdio harnessは検証境界を明記。外部に見える状態/処理なのでtaskcheck対象。
- [x] T4: 実browser結合・関連回帰と恒久smoke/docsを整える
  対象: research A6、web/tests/harness.ts::Harness/start（private child env接点）／apps-integration.spec.ts／artifacts-integration.spec.ts、新規tasks-integration.spec.ts／tasks-integration.config.ts、web/src/display-frame/entry-static.ts／tests/display-frame.spec.ts（D6）、scripts/smoke --tasks拡充、.aidev/config.yml、docs/extension-tasks.md（新規）／extensions-host.md／extension-sdk.md／node-extension-sdk.md／docs/migration/progress.md（D5）
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 両actual作者/served Vue/real same-session GUI/privatePATH 5kind fakeCLI、prepare非起動→確認→開始→保存/actual argv/cwd/PTY、明示cancel/status/no replay/late reply、native keyboard/focus/退出/PTY非漏洩、通常app/view/artifact回帰。独立committed targetの--tasks恒久smoke、親未結合穴の一覧と操作手順。test/docsのみなら独立点検はcrossへ集約し、productの権限/状態sourceを直す必要が出たらタスク単位の点検を追加する。
