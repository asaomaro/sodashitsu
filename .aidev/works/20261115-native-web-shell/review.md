# レビュー記録

## タスク点検ログ
- T1 R1: native_rpc_taskcheckがRust current producer/WS input/current consumersを正確性/規約で点検。CHECK ok / FINDINGS 0。release両入口成功。全体cross/fresh finalはT4後に実施。
- T2 R1: [should] 同epochの選択変更でactive inputまで予算を0にすると、遅延replyの精算で負値になり64KiB超を受理する。未送信分だけ破棄しactive分は応答まで保持。actual clientで再選択後に遅延reply→73728 bytes拒否/65536 bytes受理を検証。fix-only negative失敗→exact SHA復元→positive成功。根拠: web/src/client.ts select/pump [conv:regression-negative-control]
- T2 R2: 修正差分再点検 CHECK ok / FINDINGS 0。unit48/typecheck成功。
- T3 R1: [should] native history減少でwidgetの旧行が残る。history縮小時は再構成しnative history0→widget baseY0/length1を確認。fix-only negative失敗→exact SHA復元→positive成功。根拠: web/src/terminal.ts NativeDisplay.apply [conv:regression-negative-control]
- T3 R1: [should] host上padding8をfitの高さへ含め、390x728でscreen.bottom704 > host.bottom696。実client内容高（paddingを控除）と実scrollbar gutterで計算し直した。browser fix-only再build negative失敗→source/asset完全復元→再build positive成功。根拠: web/src/components/TerminalPane.vue fit [conv:regression-negative-control]
- T3 R2: 履歴縮小/fitとroot追補のfunctional/IME guardを再点検 CHECK ok / FINDINGS 0。
- T4 R1: test/doc限定予定からApp/clientの実不具合修正を含む重要taskへ変更し、今回差分を独立点検。CHECK ok / FINDINGS 0。実browser7/63unit成功、App focusとclient retry予算はfix-only正負/SHA復元あり。
- cross R1: T1〜T4のproducer/consumer・transaction/ACK/epoch/accepted操作の結合はCHECK ok / FINDINGS 0。その後のkeyboard-only受入で加えたroot修正はcross R2へ渡す。
- T4 R2: [should] 全選択→公開focusが初回paintのbusy gateを迂回し、未描画textareaへ入力できた。ready refを公開し全選択を無効化、focus/selectAll自体もpaint済みを要求する。ordered commit barrierの実browserで修正だけ戻したnegative（disabled expected true/received false）失敗→source/assets exact SHA復元→positive成功。根拠: web/src/components/TerminalPane.vue focus/selectAll、web/src/App.vue toolbar [conv:regression-negative-control]。taskcheck2回上限に達したため、この修正の独立再点検はcross R2とfresh finalで確認する。
- cross R2: 追加input結合/paint readiness/readonly UI操作の結合とT4 R2指摘修正を独立再点検。通常の実mouse clickもbusy時はCSS gateでwidgetへ届かないことをprivate fixtureで確認。CHECK ok / FINDINGS 0。

## 最終レビュー R1
fresh context web_shell_finalが全work差分を点検。
- [should] native列幅と継続セルの対応を検証しないため、cols2/text界X/cells[14,5]やtextX/cells[0,5]をcommit/描画/ACKできる。width2直後のwidth0継続と孤立width0を検証する。根拠: web/src/protocol.ts row [conv:-]
- T1 R2: 最終R1の修正に伴うsemantic producerのpartial-wide空白projectionを独立点検。計測/生成pass、row stamp/cache/chargeとraw状態不変更を確認しCHECK ok / FINDINGS 0。frontend側の2行のstrict検証とこの結合はfresh final R2へ渡す。

## 最終レビュー R2
fresh context web_shell_final_fixがR1指摘解消とc2c7190→2721b03の修正差分を再点検。strict continuation、producer計測/生成の同一projection、stamp/cache/charge、source/asset一致と実browser正負を確認しCHECK ok / FINDINGS 0。R1 should1は解消済み。最終review通算 must0/should1/nit0、coding taskcheck指摘とは別集計。

## rootの要件・価値・規約確認
AC10項目のtask coverage gap0。新規利用者はRustのURLからlogin/作成/実shell/停止・再起動・削除/clipboard/IME/再接続を操作でき、HTTP手操作を必須としない。Rustだけがapp VTを解析し、current schemaとUUID/run/CID、accepted所有/no replayを維持。旧Node引継ぎ/互換reader/旧width profileは追加していない。basic1paneを超える親T6全体、他OS/実機font/正式performanceは未完了として台帳に残す。外部worktreeのtargetを分離し、実配信asset一致も含め199unique/16smokeを確認した。
