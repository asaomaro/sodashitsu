# タスク: native server startup

## 分割 / 順序
root直列。T1はstate/actor/認可/transport/lifecycleの型と寿命が結合するためnew native runtimeへ直接接続し、実HTTP/WSで単独検証する。T2はbinary/CLIの利用者操作、T3はproduction smoke/docs、T4はtest/review/deliverで消化。概ね30fileの1つのrunnable slice。親T4全体のLAN/TLSは次slice、PTY/Vueは次の親task。各task local commit、途中pushなし。

## リスク / 点検
accepted actor/IOとserver lease、pending upgrade/失効/closing、Host-Origin/cookie、全予算/非上書きが重要。T1/T2にtaskcheck、T3の文書/新規testとsmoke設定はcross、全体fresh finalと修正差分再review必須。旧Node oracleでなくcurrent正負/実process/APIを受入にする。new機能の予防試験は不要な負対照を作らず、実不具合修正はfix-only負対照/再build/exact復元を残す。

- [x] T1: native state/auth/HTTP1/WS/lifecycleを直接結線
      対象: research A1–A9 / architecture module節、workspace Cargo.toml/server Cargo.toml/lib.rs/auth/state.rs（D2 wait_stopped）/new runtime/{mod,storage,lifecycle,transport,http,ws}.rs、domain src/lib.rs Serialize、workspace Cargo.lock、server new tests/runtime.rsと必要なunit fixture/gates、server dev依存reqwest/tokio-tungstenite/futures-util
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
      点検: private state/lease/実IO/nonoverwrite/normal restart/UUID/actor accepted intent、実HTTP/WS認可とlimits/失効/pending callback/stop、全consumer compile/適切な静的検査、重要taskcheck/local commit
- [x] T2: soda binaryとsodactl current clientを追加
      対象: architecture binary/CLI、server Cargo.toml/new bin/soda.rs、runtime/mod.rs wait error消費/専用unit（D4）、sodactl Cargo.toml/src/main.rs/new client.rs、必要なCLI正負試験/実process smoke準備
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5
      点検: exact flag/secret env/URL/期限/response cap、ready/first token/normal restart/offline reset/duplicate owner/signalsとdebug既存機能、重要taskcheck/local commit
- [x] T3: production smokeと利用手順/親進捗を同期
      対象: scripts/smoke/new smoke_server.py（または同等の実process current fixture）、.aidev/config.yml new --server入口、docs new server-runtime.md/現server-auth.md/README/migration progress/親tasks、現work検証証跡
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4, AC5
      点検: release bin/CLI/HTTPWS/保存/初期化/拒否/停止/通常restart、current15smoke入口、source/旧adapter監査/静的検査、cross/local commit
- [ ] T4: 外部smoke/fresh final/タスク別local着地（test/review/deliver）
      対象: committed隔離worktree、現work test-result/review/state/metrics、親T4進捗
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5
      点検: source非依存の15入口smoke、独立fresh final/修正再review、親T4を未完了としTLS→実PTY/Vueへ自律継続
