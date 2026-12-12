# 意思決定記録: 20261212-native-wsl-extension-webview（T7.14.linux-wsl）

## D1: Rust 拡張の検証バイナリーを `target/release/examples/app` とする
- **決定**: Rust 拡張の実機検証バイナリーとして、`crates/extension-sdk/examples/app.rs` の固定 release バイナリー `target/release/examples/app`（SHA-256: `0a041677b5ba8ab647b1f2a3901696f2c447f3999c1fe8899312b6f8415ad604`）を使用する。
- **理由**: `target/release/soda-extension-fixture` は `sodashitsu-extension-host` のプロセス起動単体試験用フィクスチャであり、SDK アプリプロトコルを実装していないため `bad_lines` で終了する。既存の Linux WebKitGTK 検証（`T7.14.app`）と同一の Rust SDK アプリサンプル `target/release/examples/app` および Node.js SDK サンプル `packages/extension-sdk/examples/app.mjs` を用いることで、同一拡張プロトコル上の WSL2 + WSLg 実機動作を正確に検証できる。

## D2: WSL2 実機検証の二段構成（`--mode xvfb` + `--mode wslg`）
- **決定**: `scripts/smoke_wsl_extension_webview.py` を `--mode xvfb`（実 `WSL_INTEROP`/`WSL_DISTRO_NAME` 保持下の隔離 X11 + `XTest` 物理対話）と `--mode wslg`（実機 WSLg `DISPLAY=:0` 起動・AT-SPI 観測・`"閉じる"` 終了・拡張＆PTY 継続）の二段構成とする。
- **理由**: Windows ホストが非アクティブ／最小化状態にあるとき WSLg XWayland（`DISPLAY=:0`）は `Map State: IsUnMapped` となり `XSetInputFocus`/`XTest` が `BadMatch` で拒否される。`--mode wslg` で実機 WSLg `DISPLAY=:0` 上の描画起動・AT-SPI・通常閉鎖・プロセス回収・継続性を確認し、`--mode xvfb` で同一 WSL2 環境上の全物理対話フロー（ログイン・操作 `0→1`・再ログイン状態維持 `1`・無効化旧実行 `404` 拒否）を確実に検証する。

## D3: 残余段階の扱い
- **決定**: `T7.14.linux-wsl` のみ `accepted` とし、`T7.14.conversation`・`T7.14.notification`・`T7.14.windows`・`T7.14.macos` は `remaining` を維持する。製品コードの変更は不要（0 行）だったため、`target/release/soda` および `target/release/soda-desktop-webview` は固定バイナリーのまま再利用した。
