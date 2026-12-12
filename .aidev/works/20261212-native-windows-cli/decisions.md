# 意思決定記録: 20261212-native-windows-cli（T9.01.windows）

## D1: `crates/sodactl/Cargo.toml` の `registration` feature 明示による最小修正
- **決定**: `crates/sodactl/Cargo.toml` の `sodashitsu-extension-host` 依存へ `features = ["registration"]` を明示した。
- **理由**: `crates/sodactl/src/ext.rs:90` は全 OS 共通で `sodashitsu_extension_host::registration::identifier` を参照しているが、Linux 側では `sodashitsu-extension-package` 経由の推移的 feature 統合で隠れていた。`registration` の依存クレートは既に `sodactl` に揃っているため、`Cargo.lock` 変更なし・新規クレートなしで Windows MSVC リリースビルドが通る最小修正とした。

## D2: Windows CLI 配布アーカイブ形式（`.zip` + `manifest.json`）と `WSLENV` による実機実行
- **決定**: Windows 配布物として `sodashitsu-windows-x86_64-cli-<commit12>.zip`（`bin/sodactl.exe`・`INSTALL.md`・`manifest.json`）を `scripts/package-windows-cli.py` で生成し、`scripts/smoke_windows_cli.py` で Windows `%TEMP%` へ展開して PE `MZ` ヘッダと SHA-256 を検証した上で、既存 `WSLENV` を除去して `WSLENV=SODA_TOKEN/w` / `WSLENV=SODA_SESSION/w` で実機 `sodactl.exe` を直接実行した。

## D3: 残余段階の扱い
- **決定**: `T9.01.windows` のみ `accepted` とし、`T9.01.macos`・`T9.02.windows`〜`T9.04.windows`・`T11.01.windows`〜`T11.03.windows` およびベースライン定義はすべて不変（`remaining` 維持）とする。
