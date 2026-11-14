# テスト結果: 拡張行codec

## 実行したもの

- cargo fmt --all -- --check: pass。
- cargo clippy --workspace --all-targets -- -D warnings: pass（修正後）。
- cargo test --workspace --locked: integration 10 passed / 0 failed / 0 skipped。
- line codecは現行oracle 148ケース/2199step。既存frame codec 288decode/12encodeと実CLIの回帰も通過。
- cargo build --release --locked: pass。
- Rust1.100.0、WSL2 Linux x86_64。

## 受け入れ基準ごとの判定

- AC1: pass — 全stepのitems/heldBytes一致。
- AC2: pass — CRLF/strict UTF8/BOM/上限/破棄後復帰/断片/未完成EOF、既定4MiB境界を比較。
- AC3: pass — 実CLI file/hex/IO/InputError/16MiB上限と既存frame入口の回帰を確認。
- AC4: pass — fmt/clippy/test/buildと外部worktree smoke。最終独立reviewは次工程で記録。

## 失敗の証跡

coding中のlint指摘を修正。

```text
$ cargo clippy --workspace --all-targets -- -D warnings
error: this `if` statement can be collapsed
  --> crates/extension-host/src/lines.rs:91:13
   |
91 | /             if matches!(self.segments.front()?, Segment::Mark(_)) {
92 | |                 if let Segment::Mark(item) = self.segments.pop_front()? {
93 | |                     return Some(item);
94 | |                 }
95 | |             }
   | |_____________^
   |
   = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#collapsible_if
   = note: `-D clippy::collapsible-if` implied by `-D warnings`
help: collapse nested if block
```

対応: let-chainへ整理。動作仕様/テスト期待値の変更なし。

## 起動確認（smoke）

staged patchを作業フォルダ外のdetached worktreeへ適用。主workのCLIでmetricsを記録し、恒久smokeCommandsを一時的に隔離先へのcdへ変更して実行後復元した。
新入口line-inspect用にsmokeCommandsの2本目を追加した。原出力/patch hashはsmoke-output.txt、smoke-environment.json参照。

```text
smoke: 20261114-extension-line-codec
$ cd /tmp/soda-line-smoke-_dk20qmj/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-line-smoke-_dk20qmj/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
smoke: pass (exit 0, 2 本)
```

## 未検証の穴（skip / 環境不足）

- Windows/macOS native build/実機は未検証。scope内の自動テストskipは0。
- JSONメソッド検証、process起動/承認/scope/流量/逆圧/停止/restartは未実装。
- server/TUI/desktop/正式性能比較は本work対象外。初回計画停止の実適用は未実施。
- 人間による最終レビューは未実施。
