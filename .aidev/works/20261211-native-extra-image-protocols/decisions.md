# 設計・実装判断: Kitty・Sixel の追加画像命令と端末上限の正式受入（T13.01.extra-protocols）

- **D1 (新規外部依存なし)**: `third_party/alacritty_terminal` の既存依存（`base64 = "0.22.0"`, `png = "=0.18.1"`）のみで Kitty `f=24`/`f=100`/ID 保存・再配置・削除/クエリ・自動寸法・`C=1` および Sixel ラスタ省略・2 引数ラスタ・VT340 既定 16 色パレットを実装し、`Cargo.lock` を不変（`--release --locked`）に保った。
- **D2 (共有上限と安全境界の不変)**: 完成 PNG 48,000B・1,024 辺・64,000 画素・1,024 セル・1 ペイン 8 資産＋最大 8 保存画像（FIFO 退避）・Sixel 64KiB/524,288 画素候補・10 秒期限を維持し、`t=f`/`t=t`/`t=s`/`o=z`/APNG/Unicode placeholder/`#16` 未定義/`#256` 以上を安全拒否した。
- **D3 (Chromium E2E 観測方式)**: xterm.js は WebGL/Canvas 描画を使うため、`.aidev/conventions/e2e-observe-browser.md` に従い、Sixel 描画はペイン実スクリーンショットの CSP 安全デコード（`createImageBitmap(new Blob(...))`）で赤系画素 `>= 20` を実測し、PTY エコーはブラウザー受信 WebSocket `framereceived`＋実行証拠ファイルで観測した。
