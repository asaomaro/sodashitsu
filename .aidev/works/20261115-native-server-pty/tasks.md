# 計画: native server PTY

## 方針 / 分割
root直列、約20fileの不可分T1 core/REST producer-consumerとT2 test/doc。余分な公開facade/dead_code抑制/段階compat bridgeを作らない。親T5の実shell操作を成立させ、WS継続配信/sequence/完全stream snapshot/Vueは直後slice。各task localcommit、最後までpush無し。

## 検証 / 独立点検
T1は状態/保存/プロトコル/権限/子所有を含むためtaskcheck。T2は試験/smoke/docsのみ、crossにまとめる。最後fresh finalと修正再review、committed外部15smoke。意味のあるbugはfix-only負対照→exact復元→再build正を他活動と重ねず実行。実稼働/元repo/credential不変更、正式性能/他OSを合格扱いしない。

- [x] T1: native domain owner/PTY owner/保存とcurrent HTTP操作を不可分に結線
      対象: research A1–A5 runtime/mod.rs Shared/start/preflight、transport.rs drain、http.rs router/auth/state、ws.rs StateRead、storage.rs StateFiles work/read/replace/new save_domain、new panes/mod.rs/hub.rs/owner.rs/snapshot.rs、server Cargoとrootworkspace/lock、new tests/panes.rs/内部所有unit、既存runtime/TLS/accepted-save consumer
      依存: なし
      AC: AC1, AC2, AC3, AC4
      点検: taskcheck。実create/input/read/resize/stop/start/delete/dynamicstate、同UUID通常restart、spawn/save失敗非成功、callback返却前leaseobserver/callerabort/coldworker/FD/停止の核を検証
- [ ] T2: 境界/失敗の実transport受入・production smoke・利用手順を完成
      対象: research A6 server/tests/panes.rsと既存runtime/TLS/CLI回帰、new実serverPTYsmokeとscripts/smoke --server、docs/server-runtime.md/pty.md/terminal-core.md/README、親T5tasks/docs/migration/progress、leaf受入台帳
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5
      点検: 個別なし（test/docのみ、crossへ）。HTTP/TLS/cookie/Origin/UUID/shape/chunk/queue/geometry/Full/非上書き、accepted保存中disconnect/stop/lease/FD、release/committed外部smokeとfresh final/全consumerstatic。親T5にstream/sequence/再接続を残して次へ
