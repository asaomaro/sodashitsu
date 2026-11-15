# 計画: 継続端末

## 方針 / 順序
約15fileの通常2task、T1→T2、root直列。親T5の最初の継続coreを実PTYで実証し、次workでserver/domainへ結線。旧compat/移行処理は追加せず未使用宣言も削除。各task localcommit、全体終了までpush無し。

## 点検
T1はkernelの動的payload/応答所有/継続資源/公開APIなのでtaskcheck。T2は未使用宣言削除とtest/doc/probeのみ、個別点検なしでcrossへ。最後fresh final/修正再review/committed外部smoke。meaningful bug修正はfix-only負対照→exact復元→再build正、並行buildと重ねない。

- [x] T1: 有界LiveSessionとkernelの動的payload上限を実装
      対象: research A1/A2 terminal/src/lib.rs Session write/update_context/resize/healthy、new live.rs、view.rs/events.rs、owned cell.rs push_zerowidth/term::input/event.rs、new live試験と既存terminal/Cell所有試験
      依存: なし
      AC: AC1, AC2, AC3, AC5
      点検: taskcheck（同kernel非journal/byte分割/資源/Poisoned/owner/sync期限）。64MiB超/100万超、全分割/invalid/resize/context/OwnerReplica/同cell上限と負対照、finite回帰/Cell16所有確認
- [x] T2: 不要な引継ぎ宣言を削除し実PTY結合/production smoke/docsを提供
      対象: research A3/A4 pty/src/lib.rs/model.rs/unsupported.rs Capabilities、examples/pty_smoke.rs、terminal/Cargo dev deps/new live_pty_smoke.rs、fixtures/pty/live_terminal.py、scripts/smoke --terminal、docs/pty.md/terminal-core.md/README/親T5progress
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5
      点検: 個別なし（宣言/test/docのみ、crossで全producerとownershipを見る）。実PTY Unicode/query唯一owner/resize/逆圧/停止/FD/同期期限、static全consumer、unsupported非成功、release/committed外部smoke/fresh final。HTTP/domain結線は次slice
