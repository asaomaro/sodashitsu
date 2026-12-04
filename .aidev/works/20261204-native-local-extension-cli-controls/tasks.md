# タスク: 通常CLIから稼働中の拡張を管理する

## 実装方針

通常CLIの実装とその境界試験、正式smoke入口と文書の2タスクで進める。[仕様](design.md) [一次照合](primary-notes.md)

## 作業順序と依存関係

下の `依存:` に従う。Terra mediumは担当の実装と試験準備を行い、差分・実行案・期待結果を渡して停止する。rootが一次照合、実行、工程記録、各タスクのコミット・作業ブランチへのpushを担当する。

## リスク / 留意点

- 一覧の完全keyを優先し、同名idの曖昧さと不正な一覧を区別する。変更POST試行後の503、伝送失敗、不正な完了応答は結果不明として再送しない。これらの境界をT1の独立taskcheckで点検する。
- T2の文書・fixtureは、CLI契約とsmoke入口・手順の一致を一回のcrossで点検する。別コンテキストの独立最終レビューは最終差分と受入証拠を対象とする。修正時は影響した差分だけ再点検する。

## テスト方針

- T1は隔離HTTP fixtureの実CLI試験に絞る。各タスク後の対象検証は既存release targetの `cargo test --release --locked` と `cargo fmt -- --check` を使う。負対照は回帰修正に適用する。
- 全ケース結合は今回のCLIと受入済み `soda` を用い、コミット済み別worktreeからの正式 `./scripts/aidev smoke` にまとめる。既受入のサーバー、TUI、保存の試験を再実行する根拠は、対応する実装や共有経路への変更。証拠は `test-result.md` の対象HEAD、実行内容、使用した配布物・必要入力の識別、結果とログ参照で足りる。

## タスク

- [x] T1: 通常ext CLIとhelpを結線し、対象解決と結果分類を実CLIで検証する
      対象: `crates/sodactl/src/main.rs` のコマンド分岐と `USAGE`、`crates/sodactl/src/ext.rs`（新設）、`crates/sodactl/tests/ext_cli.rs`（新設）。再利用 `crates/sodactl/src/client.rs::{option_pairs,server,http,response_bytes}`・`machines.rs::Server::{connect,request}`。参照 `crates/server/src/runtime/http.rs::operation_error` と同ファイルのextensionsルート、`runtime/extensions.rs` の応答、`crates/extension-host/src/logs.rs`。根拠: P1–P6
      依存: なし
      AC: AC1, AC2, AC3, AC4

  - 4操作を通常CLIに結線する。目的の処理だけを送信し、一覧とログの相関、変更完了、有界JSON、有限のphase/codeと終了コードを仕様どおり扱う。helpで引数、出力、終了コード、結果不明時の再確認を案内する。
  - 実CLIの試験は、正常操作の要求順・回数と応答、完全key優先・一意id・曖昧/欠落・重複key、送信前の引数拒否、明示HTTP拒否、一覧/ログの不正応答、変更POST後の503・切断・不正完了、出力先の失敗を少数のfixtureにまとめる。要求の記録とstdout/stderr・終了コードを観測する。

- [x] T2: 正式別worktree smoke、利用手順と検証方針を揃える
      対象: `scripts/smoke_extension_cli.py`（新設、既存のnative_ws/HTTP fixtureを再利用）、`scripts/smoke` と `.aidev/config.yml::smokeCommands`、`docs/{sodactl,extensions-host}.md`、`AGENTS.md` の「進め方」、`test-result.md`（rootの実行記録）。根拠: P7、仕様「検証と独立点検」、要件AC4–AC6
      依存: T1
      AC: AC1, AC2, AC4, AC5, AC6

  - 隔離HOME・state・ポートと通常sessionで実 `sodactl` のlist/log/reload/restartを一巡する入口を登録する。私有stateの `extensions.json`（schema_version 1）に `cli-observer` を登録し、native実行の `program` には固定済みの `target/release/examples/observer` を指定する。既存fixtureの起動と後片付けを流用し、選んだkey、取得したログ、確認できた完了を観測する。
  - 利用手順をhelpと揃え、出力先が書込み中に切れた場合はstdoutに部分バイトが残り得ることを記す。`AGENTS.md` に影響範囲での試験選択、結合の一本化、既受入領域の再利用、回帰修正の負対照、簡潔な証拠、独立点検の役割を追記する。test工程でrootが正式smokeを実行し、独立最終とstrictの通過後に履歴保持のmain統合とpushを行う。
