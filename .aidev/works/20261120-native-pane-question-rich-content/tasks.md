# タスク · 条件と添付データを持つペイン質問

## 実装方針

現行の質問を毎段階で通す。定義順の表示・回答を先に届ける。T2でコードを公開し、T2〜T4の媒体参照と準備は内部の試験から使う。この間、CLIとBの公開入口では媒体参照を固定の定義エラーで拒否する。T5で選択肢の画像・音声をCLIとBの両方で有効にし、T6で成果物の `view` も両方で有効にする。サブタスクworkは作らず、一つの質問・回答経路を段階コミットと全体レビューで扱う。

## 作業順序と依存関係

下の依存欄に従う。既存の質問の出どころ表示、同じダイアログ内の下書き、一件目の回答の扱いを維持する。

## リスクと検証

プロトコル、媒体の所有と容量、WSの認可、隔離フレームはタスク単位で独立点検する。Vueを変えるタスクは `pnpm -C web build` で追跡済みの `web/dist/` を更新して同じコミットに入れる。説明と受け入れ試験の追加は全体点検にまとめる。全体試験では実CLI・隔離したローカルと実SSH・ChromiumのDOMとネットワークを照合し、TypeScriptの固定fixtureと既存の質問の回帰も確認する。

## タスク

- [x] T1: 定義順の条件評価と下書き・フォーカスを、現行フォームのRust検証・結果とVueに組み込む。
      対象: `crates/protocol/src/pane_question.rs` Form::check_answers、`web/src/pane-questions.ts` questionResponse、`web/src/components/PaneQuestions.vue` draft / 調査「条件表示と回答」
      依存: なし
      AC: AC1, AC-I1, AC-I2, AC-I4
      点検: ワイヤ形式、後続・隠れた条件、定義順と回答の一致。固定TS fixtureを参照したRust/Vue共通例、実CLI、Chromiumの入力とフォーカス。
- [x] T2: 選択肢のコード・diffと、添付を受け付ける入力定義・公開定義の契約を作る。
      対象: `crates/protocol/src/pane_question.rs` RawForm、`crates/sodactl/src/pane_question.rs` open、`web/src/pane-questions.ts` choice / 調査「メディアの境界と所有」
      依存: T1
      AC: AC2, AC3, AC4, AC-I5
      点検: 二つの定義の上限、厳密な型、原文のコードの表示。画像・音声・成果物の発信参照は配信が揃うまで公開入口につながない。
- [x] T3: 発信元の通常ファイルとデータを検査・準備し、実I/Oと最後の参照まで容量を所有する。
      対象: `crates/server/src/runtime/pane_invocation/question.rs` serve、`runtime/questions.rs` reserve_socket/open、`crates/artifacts/src/{file,io}.rs` / 調査「メディアの境界と所有」
      依存: T2
      AC: AC2, AC3, AC4
      点検: 実fd・形式・サイズ、処理中止と物理回収、予約を解放するまで再受付を拒む観測、入力から公開用定義への変換。Bの準備は内部試験から呼び、現行RPC・ソケットの公開入口はT5/T6で接続する。
- [x] T4: HTTPS画像を準備する。全DNS応答・接続先固定・TLS・リダイレクトと中断を検証する。
      対象: `crates/server/src/runtime/questions/media.rs` Workers、`crates/server/Cargo.toml` Hyper/Rustls、参照版 `RemoteImageFetcher.ts` / 調査「メディアの境界と所有」
      依存: T3
      AC: AC2, AC4
      点検: 制御したDNS・HTTPSの接続先とヘッダー、公開範囲の否定、受信中止・部分容量の解放と警告。
- [ ] T5: 現在の質問・画面に限定したWS分割取得を接続し、全照合後の画像・音声の表示を作る。
      対象: `crates/protocol/src/pane_question.rs` 分割型、`crates/sodactl/src/pane_question.rs`、`crates/server/src/runtime/pane_invocation/question.rs`、`crates/server/src/runtime/ws/questions.rs` handle、`runtime/questions.rs` Screen::with_current、`runtime/machines/scope/tests/pane_questions.rs`、`web/src/client.ts`、`web/src/question-screen.ts`、`web/src/components/PaneQuestions.vue` / 調査「配信と隔離画面」
      依存: T3, T4
      AC: AC2, AC4, AC-I2, AC-I3, AC-I5
      点検: CLIとBで画像・音声を同時に有効化し、`view` は定義エラーを維持する。インラインと横枠、画像と試聴、Aの現行scopeと上限、質問/run/媒体/offset/総量の不一致、切詰め、旧世代への遅延を確認する。Bで取得を止めて質問を閉じ、旧分割の転送拒否と最後の参照の解放前後の容量を照合する。
- [ ] T6: 成果物の静的CSP・一回の本文送信・型別ビューとキーボード操作を接続する。
      対象: `crates/sodactl/src/pane_question.rs`、`crates/server/src/runtime/pane_invocation/question.rs`、`crates/server/src/runtime/assets.rs`、`web/src/display-frame/host.ts`、`web/src/components/PaneQuestions.vue`、参照版 `AskViewer.vue` と ask-view 資産 / 調査「配信と隔離画面」
      依存: T5
      AC: AC3, AC4, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 外部・親・同一サービスへの要求と再ナビゲーション、MarkdownとMermaid、親のTabとフォーカス、767pxの配置。配信・隔離枠を備えたコミットで `view` をCLIとBの両方で有効化する。
- [ ] T7: 実CLI・ローカルとSSHのChromiumで一連を検証し、現行の使い方を加える。
      対象: `web/tests/{pane-questions,machine-pane-questions}.spec.ts` と各ファイルの isolate fixture、`web/playwright.{pane-questions,machine}.config.ts`、`docs/sodactl.md` / 調査「配信と隔離画面」
      依存: T1, T2, T3, T4, T5, T6
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: crossに集約。隔離先でRustのreleaseをビルドし、`pnpm -C web test:browser --config playwright.pane-questions.config.ts` と `pnpm -C web test:browser --config playwright.machine.config.ts machine-pane-questions.spec.ts` を実行する。実DOM・音声・ネットワーク、ローカルと実SSHのCLI結果、各中断・再受付、通常質問の回帰、配信JS/CSSと現行Vueを再ビルドした差分を確認する。
