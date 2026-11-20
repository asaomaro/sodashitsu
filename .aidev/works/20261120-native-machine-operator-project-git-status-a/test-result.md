# 検証 — 担当ペインのGit状態取得

## T1 ペイン内のヘッダと状態文書

ペイン呼び出しのRust試験9件とGit状態の追加行・応答のRust試験2件が通過した。複数行、重複キーや余分な入力、要求と応答のサイズ超過、越境する結果パスを拒否する。状態一覧、変更なし、リポジトリなしを区別する。サーバーのライブラリのコンパイル確認も通過した。

## T2 担当ペインとBの専用経路

実行中のローカルPTYと実ブリッジを使うRust試験10件が通過した。担当ペインはBからリポジトリなしの状態を取得し、通常ペイン、追加のパス、別のソケット要求を拒否した。既存の状態取得、検索、編集、起動確認と停止の試験も通過した。

## T3 同梱CLIの引数と結果

CLIのRust試験3件が通過した。Git状態の固定要求、標準入力を読まないこと、追加引数の終了コード2、不正な応答の拒否、一件の結果JSONを確認した。既存の編集の結果分類も維持した。

## T4 実OpenSSHと4つの担当ペイン

隔離したAとBをシステムOpenSSHで結び、RustとNode.jsの依頼で起動した4つの実PTYから同梱CLIを使った。Bの固定PJにあるステージ済み・未ステージ・未追跡の3件だけを取得し、隣接パスとAの別のGit状態を除いた。通常の実PTY、別run、引数、同時枠満杯、A側の停止、元Bアプリの閉鎖、物理PJの差し替えと回線切断も検証した。既存の64 KiB読取り、一覧、検索、512 KiB編集、保存競合が通過した。

## 配布用ビルド R1

コミット `32dea35` を切り離した作業ツリーと専用HOMEで検証した。Rust延べ204件、Node.js SDK 14件、実プロセス結合6種が通過した。スモーク設定52件をバイト単位で復元し、隔離ツリーに追跡差分はない。 [生ログ](external-machine-operator-project-git-status-a-r1.log) [証跡](external-machine-operator-project-git-status-a-r1.json)

- AC1 CLIの一件のJSONと、状態あり・変更なし・リポジトリなしの現行文書を確認した。
- AC2 通常ペイン、別run、停止、元アプリと回線の失効、物理差し替え、追加の入力を拒否した。
- AC3 二件枠を既存のファイル操作と共有し、保持したログインと物理チャネルまでの処理枠、型付き相関を確認した。既存の読み取り・一覧・検索・編集も通過した。
- AC4 実Rust/Node.jsの依頼、OpenSSH、4つの実PTY、同梱CLIでBの変更だけを返した。Aの同名ファイルとAのGit状態、Bの元PJ外の変更を含まなかった。

```text
smoke: pass (exit 0)
```

## 最終独立レビュー R1 の修正

SSHのOPENに応答を返さず、物理接続の回収を同期して止めた。読取りを回収待ちの対象外に戻すと、Git状態の処理枠を先に再取得できて失敗した。修正時のソースとバイトが一致することを確認した。

```text
thread 'runtime::machines::scope::tests::machine_launch::actual_operator_edit_relay_tracks_unsent_and_lost_save_replies' (647190) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:1926:9:
an accepted OPEN still owns its project lease while the physical link is joining
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::machines::scope::tests::machine_launch::actual_operator_edit_relay_tracks_unsent_and_lost_save_replies

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 806 filtered out; finished in 0.83s
```

修正後は実際のGit状態の問い合わせで、OPENの失敗を返した後も物理回収が完了するまで枠を再取得できなかった。回収を再開して枠が戻ること、既存の保存で期限先行と切断先行の両方を確認した。起動・実RelayのRust試験12件が通過した。

## 配布用ビルド R2

コミット `e293ed3` を切り離した作業ツリーと専用HOMEで検証した。Rust延べ204件、Node.js SDK 14件、実プロセス結合6種が通過した。スモーク設定52件をバイト単位で復元し、隔離ツリーに追跡差分はない。 [生ログ](external-machine-operator-project-git-status-a-r2.log) [証跡](external-machine-operator-project-git-status-a-r2.json)

- AC1 CLIの一件のJSONと、状態あり・変更なし・リポジトリなしの現行文書を確認した。
- AC2 通常ペイン、別run、停止、元アプリと回線の失効、物理差し替え、追加の入力を拒否した。
- AC3 二件枠を既存のファイル操作と共有し、保持したログインと物理チャネルまでの処理枠、型付き相関を確認した。チャネルの開設結果が不明な場面で、読み取りと保存の枠が物理回収まで残ることを確認した。既存の読み取り・一覧・検索・編集も通過した。
- AC4 実Rust/Node.jsの依頼、OpenSSH、4つの実PTY、同梱CLIでBの変更だけを返した。Aの同名ファイルとAのGit状態、Bの元PJ外の変更を含まなかった。

```text
smoke: pass (exit 0)
```
