# 決定記録

## D1: 設定/承認storeの前提となる共通persistを独立実装する
- 背景: extension-config-approvalのdesign/architecture承認済み、T1–T3はdc09bc5まで実装済み。T4の安全IOと取消可能なcommitが未実装。
- 決定: crates/persistのbounded read/operation/atomic/lockを別workで先行し、着地後にextension-config-approvalへ戻る。
- 理由 / 代替案: domain schemaをIO層へ持ち込まず、単独検証できる共通層を数十ファイルのreviewから分離する。
- 影響: 基点dc09bc5後の計画記録commit。input-runtime依存（既存Tokio/nix）。未deliverのconfig-approvalには循環依存させない。全体T4/T6の完成とは扱わない。task別local commit、途中pushなし、履歴保持、deliverでも停止せず残taskへ戻る。

## D2: 状態図のread-only完了を明記
- 背景: architecture独立点検nit1でPreparingからDoneへの正常read/error終了が図に無いと指摘。
- 決定: Preparing→Doneの直接遷移を追加。
- 理由 / 代替案: commitしない操作も同じworker lifecycleを持つため。
- 影響: 実装方針は不変、再点検へ。

## D3: 取消後のcleanup追跡とhandle lifetimeを具体化
- 背景: cancelはworkerを中断できず、cleanupは後から完了する。!Sendだけではworker thread-localへhandleを留める誤用が残る。
- 決定: Cancelled/TimedOut outcomeにもCancellation monitorを添え、settledでtarget effect/cleanup結果を返す。FS guardはContextを借用するlifetimeも持ち、Send+'static result/別thread/globalへ逃がさない。
- 理由 / 代替案: 取消成功をcleanup完了と誤認させず、slot解放前に自前resourceが閉じる構造を型で支える。
- 影響: design/architectureの所有方針を具体化。operationのstatusにはDoneと取消原因を同じatomic wordで保持し、原因をfinishで消さない。Tokio runtimeはtime有効が前提。

## D4: 開始前closure破棄を実runtimeでも検証する
- 背景: T1のguardは開始前破棄へ対応するが、その実runtime試験が未追加だった。T5の最終AC照合で補完する。
- 決定: 終了済runtimeのhandle内でstartし、Tokioによる開始前closure破棄、callback未実行、WorkerLost/settled/slot/busy解放を確認するtestのみをT5へ追加。製品logicは変更しない。
- 理由 / 代替案: started syscallのabort保証と区別して、guard lifecycleの実際の破棄経路を確認する。
- 影響: T5対象のtest追加を明記しcross/final点検対象へ。根拠補完としてpinned Tokio runtime/blocking/pool.rsのshutdown/drainを主担当が直読（research A3の関連実装への追加lookup 1）。

## D5: test工程で受入境界の試験を補完
- 背景: AC照合でmissing errno/redaction、lock権限喪失、owner不一致の直接assertを補完する。
- 決定: test工程の不足test追加として5件目file/9件目lock/owner検査unitを追加。製品logicは変更しない。owner変更の実chownは行わずmetadata注入で拒否分岐を検証、実owner変更競合は未検証とする。
- 理由 / 代替案: 元source/live/stateへの書込みや権限変更を必要としない試験で、受入に対応する観測を増やす。
- 影響: 全workspace 121 tests/0 failed/0 ignored（compile-fail 2を含む）。このtest差分も最終独立reviewへ渡す。crossは製品差分101b1beまで0件で完了済み。

## D6: task履歴を保持してlocal deliverし、config-approvalへ戻る
- 背景: 全体121tests/外部9smoke/最終独立review0で本共通層の受入が完了。
- 決定: bb352a0/b56ed94/1f27de8/01578a9/101b1be/03b2f87のtask履歴を保持し、local deliverする。直後にextension-config-approval T4へ進む。途中push/PR/squash/rebaseはしない。
- 理由 / 代替案: 利用者の全task自律進行/最後にまとめてpush指示が優先。tracker none、remote未設定のため外部issue/default remote照合は省略。推測してremoteを作らない。
- 影響: parent全体T4/T6は未完了。公開contractはdocs/compat.md「共通persistと保存結果」、証跡test-result.md/external-smoke-env.json。storeは同一pool共有/lease下再読込/commit結果追跡を結線する。
