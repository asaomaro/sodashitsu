# 要件: 安全な有限ファイルIOと確定処理

## 背景 / 課題
拡張の設定と承認storeに、安全な読込・同時更新・取消の共通基盤が必要。原典のatomicTimeoutProbe（config-approval workのfixture/research F11）で、timeoutを返した後に開始済みの書込みが承認を保存し得ることを再現した。

## 目的 / ゴール
ファイルの所有/種類/権限/サイズを同じfdで検査し、遅いIOでも作業量を有限に保ち、取消できた操作が後でcommitせず、確定中ならその結果を追跡できる状態。

## ユーザーストーリー
- US1: 実行基盤の利用者として、壊れた/差し替えられたファイルや取消済み操作が意図しない承認・状態を保存しないようにしたい。なぜなら移行前後の安全と利用者の意図を守るため。（受入AC1–AC4）
- US2: store実装者として、共通のIO/lock/commitを再利用したい。なぜなら各domainで同じ競合の対策を重複しないため。（受入AC1–AC5）

## スコープ
Linux/WSL2向け共通persist crateのabsolute path read、nofollow/nonblock/regular/owner/mode/有限read、private tempとatomic rename、所有を確認するlock/stale処理、bounded worker/operationとcancel対commitの結果追跡。
対象外はdomain JSON/schema、承認/無効の判断、実state変更、backup/migration全体、host起動、WebUI、他OS実機の成立。公開APIは未知OSの実行を明示拒否し、最終3OS方針は維持する。

## 機能要件 / 制約
実原本/live/stateは変更しない。一時dirのみで試験する。ファイル本文/利用者path/lock nonceをdiagnosticへ出さない。readは同じfd、上限+1まででgrowth/短読みにも対応。worker/task/queueをtimeoutのたびに増やさず、busy/permit/lock/tempは実完了まで保持する。
Cancelと最終commit権は一意に決まり、cancelが先なら以後rename不可。commitが先なら開始済みsyscallを取消済みとは表示せず、InProgressで結果を追える。hard realtimeな終了時刻や開始済syscallの完全取消は保証しない。domain側は未確定結果を起動許可として使わない。
Atomicはcreate時0600、同parentのprivate tempからrenameし、自分のtempだけcleanup。lockはcreate-new0600/random mark、bounded/no-followでmarkとidentityを検査し、別のowner/置換lockを削除しない。実装時にfsync/永続保証の範囲を明記する。

## 完了条件
- [x] AC1: 実一時fileと注入IOでmissing/symlink/非通常/owner/mode/size/growth/短読みに対するsame-fd bounded readを検証し、file bytesの複製と保持を有限にする。
- [x] AC2: 2 workerまでの上限とbusy/permitの実完了までの保持、待機/遅延read中のtimeout/drop/cancelを確認し、取り残した仕事を無限に追加しない。
- [x] AC3: atomic replaceがcreate時0600で部分fileを公開せず、cancelがcommit権より先なら後続renameしない。commitが先ならInProgressから成功/失敗を確認でき、虚偽の取消成功を返さない。原典probeと同じ遅延窓を回帰試験にする。
- [x] AC4: 複数instanceのlock競合、mark/identity/owner喪失、stale二重確認、途中失敗/取消時cleanupを試験し、他のlock/tempや新しい対象を消さない。
- [x] AC5: 一時dirのみのrelease persistence_smoke、workspace fmt/clippy/tests/build/外部worktreeの全smoke、独立taskcheck/cross/final reviewを通す。public契約/制約/証跡をconfig-approvalのT4へ渡し、task別local commit後も作業を続ける。

## 未確定事項
原典と既存Rust/nix/stdのAPI、実fd/parent/renameの所有、operation outcome/worker/dropの責任をresearch/design/architectureで固定する。UI変更なし。
