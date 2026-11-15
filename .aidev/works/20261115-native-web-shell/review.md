# レビュー記録

## タスク点検ログ
- T1 R1: native_rpc_taskcheckがRust current producer/WS input/current consumersを正確性/規約で点検。CHECK ok / FINDINGS 0。release両入口成功。全体cross/fresh finalはT4後に実施。
- T2 R1: [should] 同epochの選択変更でactive inputまで予算を0にすると、遅延replyの精算で負値になり64KiB超を受理する。未送信分だけ破棄しactive分は応答まで保持。actual clientで再選択後に遅延reply→73728 bytes拒否/65536 bytes受理を検証。fix-only negative失敗→exact SHA復元→positive成功。根拠: web/src/client.ts select/pump [conv:regression-negative-control]
- T2 R2: 修正差分再点検 CHECK ok / FINDINGS 0。unit48/typecheck成功。
- T3 R1: [should] native history減少でwidgetの旧行が残る。history縮小時は再構成しnative history0→widget baseY0/length1を確認。fix-only negative失敗→exact SHA復元→positive成功。根拠: web/src/terminal.ts NativeDisplay.apply [conv:regression-negative-control]
- T3 R1: [should] host上padding8をfitの高さへ含め、390x728でscreen.bottom704 > host.bottom696。実client内容高（paddingを控除）と実scrollbar gutterで計算し直した。browser fix-only再build negative失敗→source/asset完全復元→再build positive成功。根拠: web/src/components/TerminalPane.vue fit [conv:regression-negative-control]
- T3 R2: 履歴縮小/fitとroot追補のfunctional/IME guardを再点検 CHECK ok / FINDINGS 0。
