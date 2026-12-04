# 点検記録

## Requirements R1

CHECK: findings
FINDINGS: 2
- [should][conv:-] US2の価値に対応するAC2参照がない。AC2を追記して対応。
- [should][conv:-] 利用できない理由の表示が機能要件にあるが完了条件へ載っていない。AC1へ明記して対応。

## Requirements R2

CHECK: ok
FINDINGS: 0

Sol mediumの独立contextがrequirementsだけの内部一貫性を再点検し指摘0。rootが承認しresearchへ進む。

## Design内部点検 R1（Sol medium・別context）

- [should][conv:-] design「確認IDと受付」「エラー処理と所有」: 失効WSのpruneとlookupで404/409が曖昧 / 対応: lookup前pruneで既失効接続IDは404、元/PJ証明の不一致は409、受付後失効は公開段階に従うと明記。
- [should][conv:-] design AC3: link/権限拒否の期待値が本文に不足 / 対応: rootがmemory/directoryの原文を再読し、既存のowner/mode/no-link検査と有限応答、公開済みunknown優先を追記。

## Design内部点検 R2（Sol medium・別context）

CHECK: ok
FINDINGS: 0

- rootがdesign対応11/11と最小修正を照合。サーバーの所有/保存・CLI・TUIをまたぐためarchitectureを挟む。

## Architecture内部点検 R1（Sol medium・別context）

- [should][conv:-] architecture 公開guard: 解除の旧先epochが不要であることが全変更の説明で曖昧 / 対応: 先の証明は設定/メモのみ、解除は元run/report/revisionと明記。
- [should][conv:-] architecture シーケンス: HTTP応答とshared検証の境界、consume前の要求照合と後のproof再検査を区別 / 対応: 図を最小修正。
- [should][conv:-] architecture TUI保持: 採用checkまで確認IDを持つownerが不明 / 対応: job→採用状態/結果metadataへの引継ぎと退役時の扱いを明記。

## Architecture内部点検 R2（Sol medium・別context）

- [should][conv:-] architecture 図の不明時分岐: 設定/解除にも同名メモ読取りを要求する表現 / 対応: rootが設定/解除は現在固定、メモ保存は固定確認後の同名読取りへ最小修正。上限2巡に従いR3は作らず、実装・cross・fresh finalで結合境界を点検する。

## Tasks内部点検 R1（Sol medium・別context）

- [should][conv:-] tasks T4: 実TTYの狭幅/resizeとrun/接続喪失後の明示再選択の入力・観測不足 / 対応: 実window size、元run stop/start・管理接続断、描画ACKと旧/新入力実受信の合否を追加。
- [should][conv:-] tasks 負対照: 外す検査と失敗assertの対応不足 / 対応: N1準備reportABA、N2actual rename前失効、N3遅い応答後の採用に対する限定変異と実観測を追記。

## Tasks内部点検 R2（Sol medium・別context）

CHECK: ok
FINDINGS: 0

- root最終確認でN1変異を「準備済みproofの引継ぎを受付時の現在proof再捕捉へ戻す」と限定。受付の一検査だけを削除して後続guardに同じ旧proofを残す無効な負対照を避ける。試験の範囲・合否は変えない。

## タスク点検ログ（T1・R1、別Terra medium context）

- [should][conv:-] crates/server/src/runtime/work_binding/transaction.rs:333,596 prepareのexpires_in_msが常時300000で、発行から応答までの遅れを差し引かない / 対応: 実registryの期限Instantを応答へ渡し残り時間として返す最小修正を次差分で行う。

## タスク点検ログ（T1・R2、別Terra medium context）

CHECK: ok
FINDINGS: 0

- R1の期限表示を修正済。登録済みInstantをCompletionへ渡し、実残存時間を応答する。75ms保留した実HTTP応答とregistry期限を前後時刻で照合する試験を追加。root実行検証は継続中。

## T2 タスク点検 R1（Terra medium・別context）

CHECK: ok
FINDINGS: 0

通常CLI差分を正確性・規約で点検し指摘なし。rootが結果をtaskcheckへ記録。

## T3 タスク点検 R1（Terra medium・別context）

CHECK: findings
FINDINGS: 1

- [must][conv:-] local_work Recordsは有効なdraftを表示せず選択対象へ含め、見えない未保存draftをdだけで破棄できる。rootが全draftを対象付きで表示し、draft破棄を別入力の確認画面へ移す。既存local_workspaceだけへの途中指摘は点検者が対象外として撤回し、件数に含めない。

## T3 タスク点検 R2（Terra medium・別context）

CHECK: ok
FINDINGS: 0

下書き行の表示・破棄前の別入力確認と限定試験の修正を再点検し指摘なし。上限2巡、後続の結合修正はcross/fresh finalへ渡す。

## Cross R1（独立Terra medium）

CHECK: findings
FINDINGS: 2

- [must][conv:-] `.aidev/config.yml:24` 新しい正式smoke入口の登録漏れ。rootが登録してcommitted別worktreeで検証する。
- [must][conv:-] `scripts/smoke_pane_invocation.py:756` 固定配布pairの確認後report/PJ ABA拒否が不足。rootが古い確認IDを保持した実CLI確定・メモ保存拒否と保存済みbytes不変のケースを追加する。サーバー単体のABA通過だけで配布経路を受入済みとはしない。

指摘を修正前に記録。R2ではこの2点と修正差分に限定する。

## Cross R2（同じ独立Terra medium）

CHECK: ok
FINDINGS: 0

登録と実CLIの古い確認IDを保持する2 ABA、set/write拒否、保存bytes不変、新たな明示確認の回復を再点検して指摘0。root実行PASS。crossは2巡で終了しfresh finalは別contextで行う。

## 最終review R1（fresh独立Terra medium）

- [must][conv:-] `crates/tui/src/view/tab/local_work.rs:683` 未保存確認がEdit/quitだけに限定され、編集中CtrlR→結果r再照会→Read→List→Statusと戻るとEsc閉鎖やb/c固定先変更・解除へ未確認で進める。本文保持だけではAC-I1/designの未保存時確認を満たさない。修正前に記録しcodingへ差し戻す。

その他のserver確認ID/公開guard、CLI、TUI所有/入力境界、証跡との照合で追加の具体的指摘なし。must1/should0/nit0。

### R1修正中のroot自己点検と限定照合

- [must][conv:-] 修正候補 `should_prompt_dirty` がquitまで同じ画面/owner/authorityへ限定し、退役したdirty下書きのあるInvalid/新画面でCtrl+B qを押すと即Exit::Quitして本文を失う退行をrootが発見。別contextもinput.rsの実key結線と終了分岐を確認。InvalidのEsc（TUI内に保持）とプロセスQuitを分け、旧権限を復活させず終了前確認を維持する。最終R2承認とはせずcoding修正の未解決として記録する。

## 最終review R2（同じ独立context・修正差分）

must 0 / should 0 / nit 0。R1の再照会寄り道後のEsc/b/c確認、全dirty draftのQuit保護、退役本文の読取専用/Invalid復帰と元ownerの見出しを実ソースで再点検した。正例/実TTY/単独負対照と復元/修正後committed外部正式smokeを照合して指摘0。実行はrootのみ。以前のT1〜T3/cross/R1修正済み指摘をR2へ重複計上しない。
