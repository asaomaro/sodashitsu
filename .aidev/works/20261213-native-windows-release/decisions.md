# 判断記録: 20261213-native-windows-release（T11.01.windows / T11.03.windows）

- **D1（既存 CLI パッケージャーの保全）**: `T9.01.windows` 向けに受入済みの `scripts/package-windows-cli.py` は一切変更せず、Windows 統合配布用として `scripts/package-windows.py` を新設し、3 バイナリー（`sodactl.exe` / `soda-desktop-webview.exe` / `soda-desktop-screenshot.exe`）＋`INSTALL.md`＋`manifest.json` を同梱する構成とした。
- **D2（ステージ検証後の切替と改ざん拒否）**: 通常更新および障害復旧の安全境界として、新アーカイブを別ディレクトリへ展開する前に `manifest.json` の全エントリ（バイト数・SHA-256・PE `MZ`）を検証し、1 バイトでも改ざんがあれば切替前に拒否して既存 `current/` および隔離 `soda` 状態ファイルを一切変更しない契約とした。
- **D3（非対象境界の明記）**: サーバー本体（`soda serve`）・スタンドアロン TUI・GTK 代替 UI・Windows VOICEVOX 再生・macOS は本アーカイブ対象外であることを `docs/windows-release.md` および `progress.json` の `progressNote` へ明記した。
