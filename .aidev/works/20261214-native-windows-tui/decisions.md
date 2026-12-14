# 判断記録: Windowsの端末で通常操作と再接続を行う（T9.02.windows）

- **D1（`crates/tui` 内への `soda-tui` バイナリー配置と `lib.rs` の `#![forbid(unsafe_code)]` 維持）**:
  - 理由: `crates/tui` の `Endpoint`・`Connection`・`Projection`・`screen::paint`・`screen::reconnecting` はすでに Windows MSVC でコンパイル可能であり、`lib.rs` の `#![forbid(unsafe_code)]` を緩めることなく `src/bin/soda_tui.rs` 側のみに Win32 コンソール RAII ガード（`windows-sys = "=0.61.2"`、既存 `Cargo.lock` と同版）を閉じ込められるため。
- **D2（スモーク用 TCP 転送プロキシでのループバック `Host`/`Origin` ポート書き換え）**:
  - 理由: `soda serve` は WebSocket 接続時にループバックの同一オリジン（ポート一致）を検証するため、`scripts/smoke_windows_tui.py` の強制切断プロキシは初期 HTTP/WS ハンドシェイクヘッダー（`\r\n\r\n` まで）の `127.0.0.1:<proxy_port>` を `127.0.0.1:<soda_port>` に転送し、以降の WebSocket フレームは生転送することで、本番サーバーの認証・オリジン検証を緩めずに実 TCP 切断と自動再接続を検証できるようにした。
- **D3（対象範囲の限定）**:
  - 理由: 本 work は `T9.02.windows`（通常描画・入力・同一 `run_id` 自動再接続・正常離脱）のみを対象とし、メディア・質問・通知（`T9.03.windows`）および一覧・管理操作（`T9.04.windows`）は独立した受入経路として残す。
