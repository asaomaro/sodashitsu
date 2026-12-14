# 判断記録: 通知から拡張へ進む（T7.14.notification）

- **D1（`Host::own` シグネチャー互換の維持）**:
  - 理由: 既存のサーバー側単体テスト群が `Host::own` を 7 引数で呼び出しているため、`Host::own` 内で既定の `ExtensionNotices` を生成し、`Host::start` で `ScreenPorts` と共有する `Arc<ExtensionNotices>` を差し替えることで既存テストへの不要な波及を避けた。
- **D2（サンプル拡張の `--enable-notices` オプトイン化）**:
  - 理由: 既存契約テスト（`scripts/smoke_app_sdk.py`、`web/tests/apps-integration.spec.ts`）が `examples/app.{rs,mjs}` の既定登録操作一覧が厳密に `['increment', 'echo']` であることを検証しているため、`notify` / `revoke_notice` は `--enable-notices` 指定時のみ登録する設計とし、既存テストを一切壊さずに実機通知検証を実現した。
- **D3（`confirm-open` による `(notice_id, extension_key, run_id)` 厳格検証と子回収）**:
  - 理由: 通知取得後に明示失効・拡張停止／無効化・TTL 超過が起きた場合でも誤って専用窓を開かないよう、遷移直前にサーバーの `/api/v1/extension-notices/confirm-open` で同一 `(notice_id, extension_key, run_id)` を照合し、`current` の場合のみ `soda-desktop-webview` を起動・追跡（窓閉鎖時に回収）する。
