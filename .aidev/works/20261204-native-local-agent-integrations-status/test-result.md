# テスト結果: エージェント連携の状態確認

## 対象と限定確認

基底HEADは `6ef4edf97c674c906840a95ccfcc22df6e077f06`。実装中の変更ありで、私有HOME・tmp・設定・stateを使い、実UIDの既存release targetで実行する。コマンド・cwd・exit・所要時間・ログSHAは `.git/aidev-notification-fixtures/local-work-inspection-primary/integrations-status-*.json`、生出力は同名 `.log`。製品・試験ソースは各実行前に固定した。

- `integrations-status-cli-v1`: exit 0、56.433秒。`cargo check --release --locked -p sodashitsu-protocol --no-default-features`、DTOの `agent_integrations::tests::strict_status` 1件、実CLI `--test agent_integrations_cli` 2件を通過。CLI配布用build成功。
- `integrations-status-server-v1`: exit 0、383.039秒。状態判定5件、通常WS・不正params・公開前の接続失効1件、共有graph応答2件を通過し、サーバー配布用build成功。CLI/DTOと合わせて11 unique Rustケース。
- `cargo fmt -- --check`、fixtureのPython ASTと `sh -n scripts/smoke`: exit 0。

通常認証の入口はrootが `http::session`、`Secret::parse`、`graph::start` と公開処理を直読した。actorありのbridgeはworker入場前に拒否され、actorなしはcookieから通常Secretを生成する。実WSでは未認証と公開前の接続取消を検証する。bridge専用の新しい全結合試験は追加していない。

## 受け入れ基準ごとの判定

- AC1: 限定CLI/WSを通過。専用CAの実WSS結線は正式smokeで確認予定。
- AC2: matcher・現行3種の形状・CLI静的メタデータ判定を限定試験で確認する。
- AC3: 私有設定のリンク・非通常ファイル・重複JSON・サイズ上限と、worker満杯・期限後の枠保持を限定試験で確認する。
- AC4: 正式smokeでダミー非実行、設定/state不変、秘密値の非出力を確認予定。

## 失敗の証跡

このラウンドでは失敗が発生していない。

## 起動確認（smoke）

両タスクのコミット後、同じHEADの別worktreeで、固定した配布物を使う `./scripts/smoke --agent-integrations-status` を `aidev smoke` 経由で実行する。

## 未検証の穴と対象外

個別ペインのPATH、PJ/managed/inline設定の合成・信頼、CLIの実行可否やログイン状態、実際のフック発火は静的状態確認の対象外。変更しないVue・TUI・他OS・全serverの全面再試験は行わない。

固定pairの識別は `.git/aidev-notification-fixtures/integrations-status-primary/candidate/manifest.json` に一度記録した。限定試験後のsource変更はない。
