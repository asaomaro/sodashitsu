# Decisions: 20261216-20261217-native-windows-perf (`T11.02.windows`)

## D1. Windows 比較対象と `server-tui` 比較不成立の扱い
- **決定**: 2026-12-16 利用者決定に基づき、Windows 11 正式比較の対象を Desktop アプリ（`soda-desktop-assistant-win.exe` vs Electron 45 Windows）および TUI クライアント（`soda-tui.exe` vs Node `@sodashitsu/tui`）に限定し、Windows `server-tui` は Rust `soda serve` が Linux/WSL2 専用のため「比較不成立」として明示記録する。
- **理由**: 存在しない Windows ネイティブサーバーを仮想構成で代用せず、実製品の提供範囲と 1 対 1 で対応する比較だけを受入根拠にするため。

## D2. Windows 隔離ビルドと Electron 単一インスタンス隔離
- **決定**: Windows 隔離 Node `v26.13.1` + `pnpm`・Node `176b2025` ビルド・Rust Windows ビルド（ネイティブ NTFS 上へ `git archive` 展開）をすべて `%TEMP%` 配下に隔離し、Electron 45 Windows 起動時は `--user-data-dir=<isolated_roam>` を付与する。
- **理由**: 既存の Windows システム Node や稼働中の実 Electron インスタンス（`requestSingleInstanceLock()`）との衝突および 9P 越しのビルド遅延を回避し、再現性と安全境界を守るため。

## D3. `T11.02.windows` の受入判定
- **決定**: Desktop Standby（6/6 有効, 4/4 マニフェスト検証通過, Private Bytes 0.0097×, Working Set 0.0261×, CPU 0.000%）および TUI Client 1/9/32p（18/18 有効, Private Bytes 0.0161×/0.0154×/0.0158×, CPU 0.000〜0.006%）の全条件が予算を通過し、独立最終レビュー `FINDINGS: 0`・`aidev smoke` 17/17 PASS を確認したため、`T11.02.windows` を `accepted` へ更新する。
