# 計画: native TLS

## 分割 / 順序
約20fileの不可分transport機能、通常3taskと段階commit。root直列実装。T1でlibrary/coreのproducer-consumer、T2で利用CLI、T3でrelease/doc。互換bridge/旧readerは作らない。元repo/live/credentials不変更。task毎localcommit、最後までpush無し。

## 点検 / 検証
状態/権限/所有に触るT1/T2はtaskcheck、test/docのみT3はcrossへ。最後fresh independent reviewと修正再review、committed外部15smoke。native機能正負で検証し旧golden比較なし。正式性能/他OSは親後続。

- [x] T1: current server libraryへ有界TLS/Host-Origin/Secureを直結
      対象: research A1/A2 のruntime/mod.rs Config/Shared/start、new tls.rs、transport.rs SocketIo/connection/run、http.rs valid_origin/set/clear、currentConfig全producer、server Cargo/lock、server/tests/runtime.rs/new tls.rs
      依存: なし
      AC: AC1, AC2, AC3, AC4
      点検: taskcheck（素材/IO所有、TCP/handshake/upgrade/停止、権限と非上書き）。scoped実HTTPS/WSSと異常素材/Host/Origin/stop/resource試験、existingserver回帰
- [x] T2: soda TLS起動設定とsodactl検証済HTTPS/明示CAを提供
      対象: research A2/A3 bin/soda.rs parse/USAGE、sodactl/src/client.rs endpoint/request/run/main.rs USAGE、両CLI Cargo/lock、binary_args/server_client/currentConfig consumer、scripts/smoke_server_tls.py（T2実process試験、T3でrelease入口へ接続）
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: taskcheck（CLI入力/secret/certtrust/有限read、actualprocess）。hostname/CA負試験とplainloopback継続、currentCLI回帰
- [x] T3: release production TLS smoke・利用手順・親T4受入
      対象: research A4 scripts/smoke_server.pyとsmoke入口、docs/server-runtime.md/server-auth.md/README、親tasks/docs/migration/progress、leaf試験台帳
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4, AC5
      点検: 個別なし（test/docはcrossへ）。release実TLS/WS/CLI/stop/通常restart、全consumer compiler/clippy/fmt、committed外部15smokeとfresh final。親T4評価後T5へ継続
