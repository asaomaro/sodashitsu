# 要件: 拡張設定と承認記録

## 背景 / 課題
W2aのprocess/launch/flow/request/logは移植済み。設定を承認済み実行へ結び付ける入口が未実装で、承認抜きのcontrollerを作るとプロジェクトの任意commandを動かし得る。

## 目的 / ゴール
既存設定と承認記録を失わずに読み、壊れた/読めない/権限が不適切な入力では実行へ進めず、同時更新や取消後に勝手な保存が残らない状態。

## ユーザーストーリー
- US1: 利用者として、既存の拡張設定・承認・無効の記録をRust移行後も使いたい。なぜなら設定の再作成と意図しないプロジェクトcommand実行を防ぐため。（受入AC1–AC5）
- US2: host実装者として、起動直前に再確認できる入力を取りたい。なぜなら設定差し替え・承認取消を古いcacheで見落とさないため。（受入AC2–AC4）

## スコープ
対象はextensions.json（user/project）の純粋解析と安全な有限読込、canonical root/instance key/entry digest、extension-approvals.jsonと拡張無効状態の互換読書き、同時更新のlock/atomic/取消・timeoutの境界。原典を調査して形式と保存責務を確定する。正常なstore生成ISO時刻の間引きを対応し、任意の外部at文字列で256件を超える自動間引きは明示拒否して既存記録を保持する（D3、完全locale順同等は対象外）。
対象外は実hostのreconcile/startOne、実拡張の起動/自動承認、method routing、package導入、原環境適用、Web/desktop UI、Windows/macOSの実機検証。

## 機能要件 / 制約
未知/不正設定は値を含まない診断で拒否し、一部だけ勝手に起動しない。プロジェクト拡張は既存root/id/digestの一致でのみ承認と判定する。ファイル上限と所有/権限/種類/symlink検査を同じfdに対して行い、読込量も制限する。将来版や破損は実行側へ倒さない。保存は他sessionの変更を保持し、lockの所有を失った後・取消後・取消が確定前に成立した後はcommitしない。既に確定中なら進行中と完了確認を明示し、取消成功とは返さない（D2）。設定/approvalをexecして検証しない。
既存Vue/Python/Node拡張方針と実体UUIDを維持する。stdioのrequest idやextension labelはUUIDと混同しない。実source/live/stateは不変更、試験は一時dirのみ。

## 完了条件
- [x] AC1: 原典の設定parserを実行した出所付きoracleと、default/strict項目/Unicode長（手書きlengthとZod code pointを区別）/禁止文字/allow/view定義/duplicate/cwd/user-project差を比較する。未知/不正値を実行可能なentryとして返さない。
- [x] AC2: bounded file readのmissing/symlink/非通常/owner/mode/size/UTF8/競合を一時dirで確認する。rootの正規化とproject設定の境界を原典へ照合し、曖昧/読めない入力を拒否する。
- [x] AC3: entry digest/instance keyと承認lookupの優先順位・以前の承認/拒否情報を原典oracleへ照合し、設定変更/取消/壊れた記録/将来版をfail closedにする。
- [x] AC4: 承認/無効状態の保存形式を保持し、同時更新/自分のlock喪失/古いlock/atomic更新/取消/timeoutと期限後の副作用防止を試験する。上位起動直前再確認のAPI責務を明記する。
- [x] AC5: Node/nativeの実行を伴わずに設定から承認判定までの実ファイルsmoke、workspace checks/build/隔離smoke、独立taskcheck/cross/final reviewを通しtask別local commitで継続する。

## 未確定事項
原典の保存形式、lockとatomicの責務、root/許可/Unicode規則をresearchで直読し、共通persist部品が必要かarchitectureで判断する。UI変更なし。
