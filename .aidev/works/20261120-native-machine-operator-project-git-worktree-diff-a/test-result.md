# 検証 — 担当ペインの未コミット差分

## T1 ペインの要求と結果

ペインヘッダ9件、差分の一行文書2件、Bの差分文書3件が通過した。比較結果のモードと相対パスを照合し、空・未追跡・リポジトリなしを区別する。最大の相対パスを引用符付きで表現でき、重複欄・追加の行・越境・上限超過を拒否する。

## T2 担当の確定、保持資格、物理回収

実ペイン・RelayのRust試験10件が通過した。差分操作が実PTYの取付けと元依頼の完了確認を待つこと、通常ペイン、不正な相対パス、停止済みの実行を拒否することを差分専用操作で確認した。実際のSSH多重化でOPENへの応答を保留し、期限後に失敗を返しても物理接続の回収まで枠が残り、回収後に再取得できることを確認した。

## T3 同梱CLI

CLIのRust試験4件が通過した。既定の未ステージ、ステージと相対パスの指定、要求に対応するJSON一件、未知の引数・重複・越境パスの終了コード2を確認した。既存のGit状態とファイル編集の試験も通過した。

## T4 実OpenSSHと同梱CLI

隔離したA/BでRustとNode.jsの元依頼から計4つの実PTYを起動した。ステージ済み、ファイル単位の未ステージ、未追跡本文と、別ディレクトリからのステージ済みの比較を各PTYで実行し、合計16件の結果を検証した。Aの別内容とBの固定PJの外の変更は含まれなかった。通常ペイン、担当停止、元アプリの閉鎖、プロジェクトの交換、SSH切断、共有枠の満杯でも拒否した。既存の状態、読み取り、一覧、検索、編集も通過した。

横断点検後、引数なしの全体差分を各PTYに追加した。Bの対象内の変更は含まれ、未ステージで実際に変更した隣接ファイルの名前と内容、Aの変更は含まれなかった。合計20件の差分取得と既存の試験が通過した。

## 配布用ビルド R1

コミット `b4cc121` を隔離作業ツリーと専用HOMEで検証した。Rust延べ210件、Node.js SDK 14件、実プロセス結合6種が通過した。スモーク設定52件をバイト単位で復元し、隔離ツリーに追跡差分はない。 [生ログ](external-machine-operator-project-git-worktree-diff-a-r1.log) [証跡](external-machine-operator-project-git-worktree-diff-a-r1.json)

- AC1 既定の未ステージ、ステージ済み、空の差分、未追跡本文とリポジトリなしを区別する。一件のJSONを返す。
- AC2 同じ担当ペインでも実行ディレクトリに左右されない。余分な引数、重複、越境パス、通常ペイン、失効した担当・アプリ・プロジェクト・回線を拒否した。
- AC3 要求と応答、元資格、差分の条件を照合する。開設期限の後もSSHチャネルの物理回収まで枠を保持した。Git状態や既存のファイル操作も通過した。
- AC4 実OpenSSH、RustとNode.jsの元依頼による4つの実PTYで、差分計20件を確認した。A側の差分とBの隣接ファイルの変更は含まれず、停止後や切断後の取得は拒否した。

```text
smoke: pass (exit 0)
```

## R2 の負対照

修正前の引数処理に回帰試験を加えると、オプションをパスとして受理して失敗した。修正後、同じ試験を含むCLI 5件が通過した。

```text
running 1 test
test project_read::tests::git_diff_rejects_an_option_in_place_of_the_path ... FAILED

failures:

---- project_read::tests::git_diff_rejects_an_option_in_place_of_the_path stdout ----

thread 'project_read::tests::git_diff_rejects_an_option_in_place_of_the_path' (815715) panicked at crates/sodactl/src/project_read.rs:487:68:
called `Option::unwrap()` on a `None` value
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

failures:
    project_read::tests::git_diff_rejects_an_option_in_place_of_the_path

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 22 filtered out; finished in 0.00s
```

## 配布用ビルド R2

コミット `39544ae` の同梱CLIのRust試験5件と実OpenSSH結合1種が通過した。4つの実PTYで24件の差分取得が成功し、うち4件で `--path=--staged` が接続先にある同名ファイルの本文を返した。現行の担当から `--path --staged`、`--path --path`、`--path --no-index` を渡すと、標準出力なしで終了コード2を返した。追加の検証でも先の固定範囲と失効の結果を維持した。 [生ログ](external-machine-operator-project-git-worktree-diff-a-r2.log) [証跡](external-machine-operator-project-git-worktree-diff-a-r2.json)

```text
smoke: pass (exit 0)
```
