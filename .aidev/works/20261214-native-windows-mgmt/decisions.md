# 判断記録: WindowsのCLI・TUIで対応する管理操作を使う（T9.04.windows）

- **D1（既存 Windows MSVC バイナリーの再利用と実機管理契約検証）**:
  - 理由: `crates/sodactl/src/main.rs` のリモート HTTP 管理コマンド群および `crates/tui/src/bin/soda_tui.rs` はすでに `x86_64-pc-windows-msvc` でビルド可能であり、重複実装を増やさずに Windows 11 実機での権限分離・管理 CRUD・TUI 連携・セッション失効を直接検証するため。
- **D2（ローカルペイン状態確認の入口）**:
  - 理由: `sodactl pane info/status` はリモートマシン指定（`--machine <UUID>`）専用、`pane --current` は Linux 専用であるため、ローカルペインの `run_id` 検証には `sodactl.exe graph show --json --url <url>` と `GET /api/v1/panes/<pane_id>/status` を用いる。
- **D3（対象範囲の限定）**:
  - 理由: 本 work は `T9.04.windows`（重み `1/12`）のみを対象とし、`T9.03.windows`（メディア・質問・通知）および `T9.04.macos` は `remaining` を維持する。
