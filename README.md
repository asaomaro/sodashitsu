# Sodashitsu — Rust migration

エージェント実行基盤 **Sodashitsu（操舵室）** を、既存の操作・通信・データを維持しながら軽量化する移行用リポジトリ。

作業フォルダは利用者指定の `/workspaces/sodashiitsu-rust`。既存 TypeScript リポジトリとは独立して管理する。
全体設計・構造設計・段階分割を作成し、**autonomous で実装を進めています**。
現在の Rust 成果物は binary codec・拡張の行 codec と診断用 CLI。opt-inのLinux process transportと、Node/native/legacy拡張の起動準備、流量制御/通知キュー、opt-in JSON header解析と不正行制御、受信rateのIO結線と有界stderrログを追加しました。共通persistの有限IO/取消とatomic replace/協調lock、opt-inの設定/ルート探索・承認/無効状態storeを追加。opt-inの承認/scope/起動直前再確認・通信・保存追跡・監視を結ぶhost controllerも追加しました。実サービスとpackageの結線は未完了です。有限入力のRust端末状態コアも追加しましたが、問い合わせ/metadataの有限APIを追加し、長時間pane/原典snapshot/実PTYへの結線は未完了です。server/TUI/desktop はまだ未実装です。

## 現在の方針

| 対象 | 方針 |
|---|---|
| サーバ、CLI、TUI、デスクトップの処理 | Rust |
| Web UI、操舵室/エージェント窓 | Vue を維持。デスクトップ側の WebView は必要時に利用 |
| 立ち絵・会話・通知・設定 | Rust のネイティブ UI。OS/メディア機能も移行対象として確認 |
| JavaScript 拡張 | Node.js を維持 |
| Rust 製拡張 | 実行・配布を追加。別プロセス＋NDJSON を維持 |
| 音声合成 | 既存 Python を維持 |

## 作業を再開する

```sh
cd /workspaces/sodashiitsu-rust
./scripts/aidev status
./scripts/aidev doctor
```

通常は requirements → research → design → architecture（必要時）→ tasks → coding → test → review → deliver。
full / autonomous。工程ごとの検証・独立点検を通して進み、利用者の方針判断が必要な場合だけ確認する。
ハーネスを `.claude/skills/aidev-*` に同梱し、POSIX 版 CLI は Node.js を必要としない。

- [移行方針・参照元](docs/migration/policy.md)
- [契約・機能の準備台帳](docs/migration/contracts.md)
- [性能条件・採取手順](docs/migration/performance.md)
- [最初の要件案](.aidev/works/20261114-rust-migration/requirements.md)
- [全体設計](.aidev/works/20261114-rust-migration/design.md)
- [事前調査](.aidev/works/20261114-rust-migration/research.md)
- [対抗レビュー](docs/migration/adversarial-review.md)
- [実測の条件と証拠](docs/migration/evidence/20261114/README.md)

初回の work は全体の要件を確定し、調査と設計から段階別 work の境界を決める入口。
全製品の実装を単一の変更へまとめない。実装を開始する前に、検証可能な最初の範囲と実際の smoke コマンドを確定する。

## 最初の Rust 成果物を試す

```sh
cargo build --release --locked
./target/release/sodactl compat frame-inspect --hex 0200500018004869
./scripts/smoke
```

[互換検証・開発手順](docs/compat.md)。実利用の soda/sodactl へ置換しないでください。

JSON値・拡張応答のlibrary境界は `./scripts/smoke --json-boundary` でNode/nativeの往復を検証できます。承認に基づく製品hostの起動・routingは引き続き移植中です。

端末状態コア（有限入力、属性/mode、query/metadata、2文字幅profile）の段階受入と既知差は[端末コア](docs/terminal-core.md)。`./scripts/smoke --terminal`でNodeを起動せずrelease成果物を検証できます。
