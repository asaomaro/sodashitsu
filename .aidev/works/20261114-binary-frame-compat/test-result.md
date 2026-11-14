# テスト結果: binary frame 互換実装

## 実行したもの

- `cargo fmt --all -- --check`: pass。
- `cargo clippy --workspace --all-targets -- -D warnings`: pass（coding中の指摘修正後）。
- `cargo test --workspace --locked`: integration test 6 passed / 0 failed / 0 skipped。
  library decode288/encode12、実CLI hex288/file10、引数/IO/16MiB境界を含む。
- `cargo build --release --locked`: pass。
- Rust1.100.0、WSL2 Linux x86_64。

## 受け入れ基準ごとの判定

- AC1: pass — source/hashつき現行oracleとencode/decodeを比較。
- AC2: pass — BOM/不正UTF8/ID長/geometry/rawbytes/エラー優先順を含むfixtureに一致。
- AC3: pass — 実binaryのfile/hex/IO/引数/上限・stdout/stderr/exitを確認。Rust CLIはNode/Pythonを呼ばない。
- AC4: pass — fmt/clippy/test/release buildと隔離worktree smokeを通過。最終独立reviewは次工程で記録。

## 失敗の証跡

coding 中の最初の lint で Rust1.100 の新しい lint に該当。functional test は通過。

```text
$ cargo clippy --workspace --all-targets -- -D warnings
error: using `chunks_exact` with a constant chunk size
  --> crates/protocol/tests/oracle.rs:11:10
   |
11 |         .chunks_exact(2)
   |          ^^^^^^^^^^^^^^^ help: consider using `as_chunks` instead: `as_chunks::<2>().0.iter()`
   |
   = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#chunks_exact_to_as_chunks
   = note: `-D clippy::chunks-exact-to-as-chunks` implied by `-D warnings`
   = help: to override `-D warnings` add `#[allow(clippy::chunks_exact_to_as_chunks)]`

error: using `chunks_exact` with a constant chunk size
  --> crates/sodactl/src/main.rs:54:14
   |
54 |             .chunks_exact(2)
   |              ^^^^^^^^^^^^^^^ help: consider using `as_chunks` instead: `as_chunks::<2>().0.iter()`

error: using `chunks_exact` with a constant chunk size
  --> crates/sodactl/tests/cli.rs:38:10
   |
38 |         .chunks_exact(2)
   |          ^^^^^^^^^^^^^^^ help: consider using `as_chunks` instead: `as_chunks::<2>().0.iter()`
```

対応: 3箇所をas_chunksへ変更。動作仕様の変更やlint抑止は行わない。

## 起動確認（smoke）

実装を含むstaged patchを、作業フォルダ外のdetached worktreeへ適用して実行した。
主workのCLIがmetricsを記録するよう、smokeCommandを一時的に隔離先へのcdへ切替え、実行後に恒久値へ戻した。
パス/patch hash/終了コードはsmoke-environment.json、原出力はsmoke-output.txt。
新しい入口file/hexはこのsmokeの9起動で直接検証しているため、同じ入口を別smokeCommandsへ重複登録しない。

```text
smoke: 20261114-binary-frame-compat
$ cd /tmp/soda-rust-smoke-s61hc8tb/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
smoke: pass (exit 0)
```

## 未検証の穴（skip / 環境不足）

- Windows/macOS native build/実機は未検証。scope内自動テストのskipは0。
- server/TUI/desktop/PTY/既存全CLIは本workの対象外であり未実装。
- 正式なCPU/メモリ/起動/遅延の性能受入は未実施。codec結果から性能改善を主張しない。
- 人間の最終レビューは未実施。
