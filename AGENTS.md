# Sodashitsu Rust migration

製品名は **Sodashitsu（操舵室）**。サーバ/端末版は `soda`、外部 CLI は `sodactl`。
作業フォルダ名 `/workspaces/sodashiitsu-rust` は利用者の指定をそのまま採用した。

## 作業の入口

- まず `README.md`、`docs/migration/policy.md`、`.aidev/current` と対象 work の成果物を読む。
- `./scripts/aidev status` で状態確認。新規セッションでも `./scripts/aidev` を使える。
- aidev は full / autonomous（2026-11-14 利用者指示）。利用者の方針判断が必要な事項だけ確認する。要件 → 調査（推奨）→ 設計 → 構造設計（必要時）→ 作業分解 → 実装 → 検証 → 独立レビュー → 着地。
- 最新利用者指示: 全タスクをaidevで管理し、検証・独立点検後にタスク単位でlocal commitする。途中pushはせず、全タスク完了時にlocal履歴をそのまままとめてpushする。squash/rebaseしない。方針確認が必要な場合以外はworkのdeliverでも停止せず次の未完了タスクへ進む。
- 状態・承認・メトリクスは aidev CLI で更新する。承認を捏造せず、未承認の工程を越えて実装しない。
- 現在の Rust 実装は binary codec・拡張の行 codec・診断用 CLI とopt-inのLinux process transportと起動準備、同期のrate/outbox、opt-in JSON header/不正行状態、受信rateのIO結線と有界stderrログ。共通persistの有限IO/取消とatomic replace/協調lock、opt-inの設定/ルート探索・承認/無効状態storeを追加。opt-inの承認/scope/起動直前再確認・通信・保存追跡・監視を結ぶhost controllerを追加。実サービスとpackageの結線は未完了。server/TUI/desktop の完成と混同しない。
- 起動確認は `scripts/smoke`・`scripts/smoke --lines`・`scripts/smoke --process`・`scripts/smoke --launch`・`scripts/smoke --flow`・`scripts/smoke --input`・`scripts/smoke --requests`・`scripts/smoke --contracts`・`scripts/smoke --persist`・`scripts/smoke --config`・`scripts/smoke --json-boundary`・`scripts/smoke --controller`・`scripts/smoke --terminal`・`scripts/smoke --pty`・`scripts/smoke --session`（release CLI と外部 fixture）。server 導入後は login/PTY/Vue 操作の smoke へ拡張する。省略して合格扱いにしない。

## 移行の不変条件

- 別リポジトリとして段階移行する。参照元 `/workspaces/sodashitsu` と `/workspaces/sodashitsu-main-live-assistant-agents`、稼働中サーバ、実利用の state-dir は変更しない。
- 比較検証には独立した状態ディレクトリ・ポートを使う。同じ PTY・状態ファイルを新旧サーバで二重に所有しない。
- 最新方針は **JavaScript 拡張を Node.js 据え置き、Rust 製拡張を追加**。Bun / QuickJS / Boa / 独自 JS SDK は今回の移行対象外。
- Vue の Web UI とエージェント窓の端末機能、音声合成 Python は維持する。WebSocket / HTTP / バイナリフレーム / 認証 / 保存形式は振る舞いまで互換対象。
- デスクトップの立ち絵・会話・通知・設定はネイティブ化する方針。録音・画面取得・OS 読み上げ等の代替も確認し、見た目だけで完了としない。
- 新規の実体 ID は UUID。復元・移行で既存 ID や利用者設定を黙って作り直さない。
- 拡張の別プロセス実行は OS 権限の sandbox ではない。承認・範囲・整合性・流量制限・子孫停止を既存より弱めない。

## 作業の分割と検証

- 全面書換を 1 PR にまとめない。数十ファイルを超える見込みなら要件/設計時点で、独立して検証・切り戻せる work に分ける。
- 独立したタスク点検は状態・保存/復元・プロトコル・レイアウト計算・安全等の壊れやすいタスクを対象にする。対象を tasks に記す。
- 最後の独立レビューは実装担当とは別のコンテキストで行う。修正にもその差分の再レビューを行う。
- 実行済みの全体テストを理由なく二重実行しない。自分で修正した場合や統合で影響した場合は必要な範囲を再実行する。
- 既存 E2E の失敗切り分けは作業側/参照側各 2 回まで。同じ結果なら証拠を保存する。
- 数値は測定条件と対象プロセスを併記する。WS/RSS の単純合計を OS 全体の解放 RAM と扱わず、未検証の削減率や完全互換を断定しない。
- 回帰修正や E2E に関する継承規約は以下の索引から読む。

<!-- aidev:conventions -->
- E2E を書く・直すとき → .aidev/conventions/e2e-observe-browser.md
- 不具合を直して回帰テストを足すとき → .aidev/conventions/regression-negative-control.md
<!-- /aidev:conventions -->

JSON境界を変更するときは `docs/compat.md` の「JSON値と応答の境界」を確認する。nativeでの数値検証とwire正規化を混同せず、replyの生成失敗でbad-lineやqueueを変更しない。Node/nativeのrelease往復は `./scripts/smoke --json-boundary`。

端末状態コアは`docs/terminal-core.md`を先に読む。finite Sessionをlive paneへ接続しない。互換query/metadataは原典133case/2widthと50pathの比較範囲で検証し、実PTYの単一応答ownerとReplica roleは未結線。deprecated take_native_responsesはtake_responsesのalias。固定47/92caseも保持し、known-differences.jsonの差が増減したらrootで原典を確認してから改訂する。

整形チェックはvirtual workspaceの`cargo fmt -- --check`を使う（全memberを対象）。`cargo fmt --all`はpath依存の固定外部sourceまで再帰するため使わない。owned alacrittyはupstream規約を保持し、tools/compat/terminal/kernel-sha256.json/patchで別途監査する。

Linux raw PTYの独立adapterは`docs/pty.md`。process opt-in以外はUnsupported。IO/signal/time有効のTokio内で使い、readとExitObserverを進めてからruntimeを終える。finite Sessionへ直接つながず、live/UTF8 decoder/ANSI/製品保存/更新broker/他OSの成立と混同しない。原典/registry/unsafeの一次照合はroot。

保存sessionの純粋domain境界は`docs/session-domain.md`。原典329case/2明示JSON境界差と固定予算を保持し、schema成功を復元/起動/認可と同一視しない。一般保存IDは再採番しない。
