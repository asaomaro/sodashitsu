# 計画: native端末の継続配信と再接続

## 方針と分割
不可分のcurrent stream契約を通常tasksの段階的commitで実装する。subtask分割なし。root実装/一次照合、重要T1/T2だけtaskcheck、test/docsのT3はcrossへ。全体fresh final/修正再review必須。leaf終了後親T5更新→Vueへ継続。途中pushなし。

## 作業順序と依存
T1 native確定描画状態→T2実通信/入力fence→T3結合/実process/文書。旧snapshot readerやraw再解析へのfallbackは作らない。

## リスク / 点検
Rowの全mutable経路/clone/serdeとCell16byte維持、lazy cache/共有budgetの最終drop所有、途中parser/sync、atomic購読、send取消/slowreader/失効、sameUUID別run/input fenceを重点点検。画像/他OS/正式性能は後続。回帰修正はfix-only負対照とexact restoreのrawを残す。

## タスク
- [x] T1: compact native render snapshot/cacheとsemantic状態を実装する
      対象: third_party/alacritty_terminal/src/grid/row.rs、crates/terminal/src/view.rs/live.rs/lib.rs、新render module/tests、Cargo設定、owned provenance（research A1,A2）
      依存: なし
      AC: AC2, AC4, AC5
      点検: taskcheck対象。全mutable path/clone/reset/resize/scroll、同一rowのArc再利用、UTF8/REP/sync/alt/色/mode、per-pane/global budget/last-drop、Cell16byte、scoped terminal/kernel tests
      進捗: terminal50試験、kernel stamp3/Cell所有9、terminal clippy/fmt、workspace全target compile成功。T1独立点検0件。WS接続はT2。
- [x] T2: owner/Hub/WS購読とcurrent connection/run fenceを結線する
      対象: server runtime/panes owner/hub/mod、ws.rs/lifecycle.rs/http.rs、必要なruntime settings、current API consumers/tests（research A3,A4,A5,A6）
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5
      点検: taskcheck対象。atomic snapshot→latest watch、30fps/lazy cache、bounded pages/commit/sequence、domain/exit、accepted intent/lease、失効/停止/古いrun/connection/再接続をscoped実通信試験
      進捗: owner/Hub/WS/HTTP/current consumerを結線。server61unique、release HTTP/WS+TLS/WSS smoke、fix-only正負/復元2件、clippy/fmt成功。T2点検はdoc should1を修正し再点検0。
- [x] T3: 実WS/WSS/PTY・外部release検証と利用手順を整える
      対象: server integration tests、scripts/smokeとserver release probe、docs current API/progressと親tasks（research A6）
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5
      点検: doc/test中心なのでtask単独は省きcrossへ。実processの連続出力/再接続/resize/EOF/stop-start/logout/slowreader/globalstop、全consumer static、committed外部smoke、fresh final。全体testは変更/失敗の理由なく二重実行しない

      進捗: T3の追加境界7試験/clippy/workspace static/cross0済み。committed外部smokeはtest工程、fresh finalはreview工程で消化するためT3のチェックはそれらの完了後に行う。

      完了: afe9fb2のcommitted外部15smoke成功/config exact restore、fresh final R1ゼロ。T3後半をtest/review工程で受入済み。
