# 検証 — 接続先Bの固定プロジェクトのGit状態

## T1 専用文書

Rust tasks 60件、workspace-files 47件が通過した。プロジェクト内の変更、変更なし、リポジトリなしを区別した。相対パスと状態コード、2000件の上限、4つの相関識別子、重複と余分な入力を検証し、パス・コマンド引数・作業先を任意指定できないことを確認した。

## T2 固定ルートとGit枠

Git関連のRust試験29件が通過した。固定FDを使った実Gitの結果が、同じサブディレクトリで通常入口が返す結果と一致し、隣接ファイルは含まなかった。Git子を停止させたまま他の枠を占有して通常Git要求がbusyになることを確認した。子が観測中にプロジェクトを物理差し替えすると、結果を破棄してStaleを返した。子を回収した後は枠を再取得でき、既存のGit履歴・差分・隔離の試験も通過した。

## T3 現行の端末Actorと公開時の照合

実ブリッジを使うRust試験17件が通過した。正しい端末Actorからだけ、元プロジェクト内の実Git変更を取得できた。別Actor、通常のチャネルと公開HTTPを拒否し、本文の容量、送信途中の受信期限、通常Gitと共有する枠を確認した。Gitが読み終えて公開する前に元プロジェクトが物理差し替えされた場合は、409を返して結果を出さなかった。既存の編集とブリッジの権限も検証した。

## T4 Bの実OpenSSHと実Git

隔離したBにシステムOpenSSHでつなぎ、RustとNode.jsから出した現行の依頼でGit状態を取得した。元PJはリポジトリ下のサブディレクトリで、ステージ済み・未ステージ・未追跡の3件を相対パスで返し、隣接ファイルを除外した。通常WebのGit状態と一致し、Gitのindex・HEAD・lockに変更がなかった。別Actor、任意引数、別runと引受、GET、公開と汎用の経路、4 KiB超過を拒否し、差し替えを観測した依頼は元の場所を戻しても拒否した。

## 配布用ビルド R1

コミット `1d3cef9` を切り離した作業ツリーと専用HOMEで検証した。Rust延べ198件、Node.js SDK 14件、実プロセス結合6種が通過した。専用Git状態、通常の実Git状態・差分・履歴、B単体の編集、A/Bのファイル操作、通常ブリッジ、通常Webファイル操作を含む。スモーク設定52件をバイト単位で復元し、隔離ツリーに追跡差分はない。 [生ログ](external-machine-operator-project-git-status-b-r1.log) [証跡](external-machine-operator-project-git-status-b-r1.json)

- AC1 Bの相対パス、ステージと作業ツリーと未追跡、空の状態とリポジトリなしを確認した。Bのサブディレクトリ外は状態に含まない。
- AC2 正しい元依頼と端末Actorに限った。別Actor・run・引受、通常と公開の経路、任意引数を拒否した。
- AC3 通常Gitと共有する枠、同じ物理ルート、子の回収、受信と公開の期限、途中のルート差し替えを確認した。
- AC4 実RustとNode.js拡張、実OpenSSH、実Gitと通常Webの結果が一致した。index・HEAD・作業ファイルを更新しないことを確認した。

```text
smoke: pass (exit 0)
```

## 最終独立レビュー R1 の修正

実ブリッジ17件が通過した。Git状態の観測直後に `.git` だけを物理差し替えし、元プロジェクトを変えずに公開結果が409になることを確認した。元のメタデータを戻すと元の依頼で再び取得できた。別の実チャネルではテストのGit子を実際に起動して回収開始を停止し、Bの応答待ち期限で503を返した。子は生存し、operator I/Oと既存のGitの枠がそれぞれ一つ保持されていた。回収を再開するとPIDが消え、両方の枠を再取得できた。

公開時のGitメタデータ照合だけを外すと、元プロジェクトの照合は残っていても以下で失敗した。変更を復元し、バイト単位で一致を確認した。

```text
thread 'runtime::bridge::service_tests::operator_project_git_status_checks_terminal_scope_through_publication' (437911) panicked at crates/server/src/runtime/bridge/service_tests.rs:1433:9:
the previous .git directory no longer authorizes its result
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 806 filtered out; finished in 2.15s
```
