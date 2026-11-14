# 要件: 拡張host controller

## 背景 / 課題
親20261114-rust-migration T4ではline/process/launch/flow/config/approval/state/JSON応答の部品が完成したが、部品をつなぐ製品hostの制御が無い。設定の変化と非同期読込み・停止・再起動の競合で、未承認や無効な拡張を動かす、古いrunの要求が残る、子や要求が増え続けるリスクを解消する必要がある。

## 目的 / ゴール
利用者が登録したNode/別実行ファイルの拡張だけを、現在の設定・承認・無効状態・workspace scopeに従って起動・維持・停止できる、Rust hostの制御経路を成立させる。古い実行/停止後の処理に操作権を残さず、継続障害や入出力にも有限な資源を使う。

## ユーザーストーリー
- US1: 利用者として、承認/無効化/設定変更を実際の実行に反映したい。なぜなら未承認のプロジェクトcommandが実行されては困るため。（AC1, AC2, AC5）
- US2: 拡張作者として、再起動/hello/panes/応答とscopeが維持されることを求める。なぜなら既存Node拡張とRust拡張を同じhostで使うため。（AC3, AC4）
- US3: 運用者として、停止・障害・大量出力で資源が残らず、状態/制約を確認したい。なぜなら軽量なエージェント基盤を継続稼働するため。（AC2, AC3, AC6）

## スコープ
対象はextension-hostの設定/承認/state/根とscope/desired reconciliation/唯一の起動経路/run寿命/要求pump/応答/逆圧/停止/restart/backoff/ログを既存部品へ結ぶcontroller、およびsession/display等へ接続する明示的なportsと実Node/native fixture検証。親T4のcontroller部分を実装する。
各service method本体、session/domain/event bus実装、HTTP/WS server、plugin package導入、Vue/UI/desktop/PTYは別work。未移植serviceは明示したportで接続し、stubを製品機能完成と扱わない。Nodeは既存拡張の実行に維持し、JSエンジンをRust hostへ組み込まない。Linuxで実動検証し、他OSを成立済みとしない。

## 機能要件 / 制約
- 初回/再読込み/再起動すべてで同じ起動認可を通す。user/project config、project digest承認とstate disabledを起動直前に再確認する。変化/未承認/不正/未確定write/期限切れでは新規起動しない。
- 原典のuser設定/disabledの一時timeout時は現実行を維持し新規起動を見送る。project承認の不読/timeoutは停止側に倒し、他のtimeoutを理由に失効済み承認を維持しない。壊れたdisabledは全無効。
- workspace-root対応は完成してから公開し、workspaceの場所の変更/削除はscope検査から直ちに除外する。root不明をrootなしとして恒久cacheしない。projectは同じcanonical rootの実在paneだけ、userは実在paneを対象にする。
- runIdはUUID、停止/差替え時には先に操作権/所有資源を失効してからprocessを止める。古いIO/async完了/exit/timerは新runへ影響せず、停止中読込みの完了で後から起動しない。
- 同時実行32、project roots32/各file16等の現行上限を維持し、現実行を後順位のため追い出さない。root/file IO、command/event/packet/response/pump/handlerを有限にし、無制限の待機future/worker/queueを作らない。既存shared total入力rateとoutbox/transportを接続する。
- hello→panes、差分panes/owned event、business error/不正行counter、stderrログと停止理由を維持。scopeを跨ぐactionや古いrun応答を渡さず、必要な所有資源を閉じる。
- 正常終了はexited、異常は指数backoff/5回failed/60秒安定時の回数再計算。手動restart/reloadの復帰と停止後の再startを原典に照らして検証する。
- UIだけの承認/拒否/取消/入切は呼出元権限を検査し、保存のPending/Unknownを成功と混同しない。ログへcommand/params/秘密を出さず、source/live/stateを変更しない。

## 完了条件
- [ ] AC1: 実storeによりuser/project desiredと起動直前のconfig/digest/approval/disabled再確認が動き、未承認/変更/不正/未確定writeは起動しない。認可を通るspawn経路を一つにする。
- [ ] AC2: stop/epoch/runId失効とcleanupを実子で確認し、read/prepare/handler中のstop、古いexit/応答、二重start、容量超過で後から起動/権限復活/無制限保持がない。
- [ ] AC3: 原典採取または固定一次根拠で正常/異常終了・backoff/stable/crash上限・restart/reload・transient/failclosedと有限queue/pump/rate/response/ログを検証する。
- [ ] AC4: 現在のworkspace/pane scope、hello→panes、event/所有資源失効をports経由で検証し、Node/native実行のrelease往復が通る。未移植serviceは明示し完成としない。
- [ ] AC5: screen限定のapproval/deny/revoke/enabled操作と永続結果を結線し、stale digest/read failure/Pending write時の起動抑止と承認失効を検証する。
- [ ] AC6: workspace checks/default/release/外部worktree全configured smoke、必要taskcheck/cross/独立最終reviewを通す。local task commitを保持してpushを保留し、親残タスクへ継続する。

## 未確定事項
原典controllerのscope/reconcile/startOne/finishRun/onExit/timerとservice portsの境界、既存process spawn awaitの原子的な失効・資源所有、読込み並列度/全体timeoutと一時失敗の分類、bounded dispatcher設計をresearchで確定する。既存全体方針で解ける実装判断はautonomousで進める。
