# 検証記録: 拡張の画面管理

## coding T1
- `cargo test -p sodashitsu-extension-host --features controller --test controller_runtime`: **19 passed / fail0 / skip0**（raw t1-core-19.txt）。新metadata/candidate・wrong digestで保存/対象run無変更・実保存とclone不変のcompleted_at・不正stateを保全した失敗時刻を検証。
- `cargo check --workspace --all-features --all-targets`: pass（t1-check.txt）。
- `cargo clippy -p sodashitsu-extension-host --all-targets --all-features -- -D warnings` / `cargo fmt -- --check` / `git diff --check`: pass。
- `scripts/smoke --controller`: 実Rust/Nodeのhello/panes/features/errors/restart/screen-only disable/shutdown成功。raw t1-controller-smoke.txt。今回のAPI使用5callをcurrent署名へ更新し、旧署名aliasを残していない。

## 失敗の証跡
T1実装では失敗なし。上流文書の指摘はdecisions/doccheck記録へ保存。

## 起動確認 / 未検証の穴
上記はcore scoped smoke。製品管理API/UI・外部committed worktree smoke・fresh finalはT2以降で実施する。正式性能/他OS/親全機能の完了を意味しない。
