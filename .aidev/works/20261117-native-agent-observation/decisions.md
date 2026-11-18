# 決定記録

## D1: 操作元/追加入力の前提となるread-only担当観測を先行する

- 背景: T7の残operator/task.promptは別PC/machine/remote workと実担当のidle確認に依存する（固定参照docs/plugin-agents.md、extensions/TaskAgentLauncher.ts、agent/AgentMonitor.tsをRootがread-onlyで確認）。Rustにその観測producerが無い。架空の担当/ready/claimを置いてrouteを完成扱いにしない。
- 決定: 上位T8の共通PJ/pane producerをT7 operator/desktopの前提として先行できる方針に沿い、実owned PTY/current担当の識別・観測と最小表示を独立familyとして実装する。T7/T8全体の完了は判定しない。
- 理由: 現在のactual runとforeground実体を後続へ渡す前に、状態/鮮度/unknownと実行権限を分離できる。remote request/accept/claim/入力を同時に作ると未完成providerの告知や循環依存になる。
- 影響: operator/task.prompt、machine/remote work、実制御/desktop、残agent機能は上位未完了。対応CLI/判定根拠/方式/境界/予算はresearch/designで確定し、無制限pollや旧Node互換は要求しない。charter無し、full/autonomous/task local commit/途中push無しを継続。

## D2: demand-driven観測とscreen inferenceの限定
- 調査: research F1–F10。safe master ioctlを隔離PTYで確認。proc childrenの欠落、CLI画面/hookの条件、既存no-match idleを確認した。
- 決定: 開く/明示更新時だけcurrent owned runを有界に観測する。未操作paneへの定周期IO、全文history複製、無根拠idle/ready/completionは作らない。UIの期限timerは表示をstaleにするだけ。画面判定はClaude/Codexの限定された正の形だけにし、全てscreen inferenceと表示する。
- 代替: 常時pollは軽量性と未購読時の不要IOに反する。hook必須化は現在のPTY以外の新しいreport/導入/設定権限が必要なため、後続のactual hook対応まで保留。full app-server置換は既存対話TUIを維持する範囲を超える。
- autonomousのため追加の人間ゲート無し。設計承認に含めて点検する。

## D3: 単層3子と親統合
- 大規模/高結合のため01-core、02-runtime、03-uiへ分割し、親T4はcodingを行わず統合test/review/deliverで消化する。子単独の合格で全ACを完了にしない。途中push/PR無し、review済みtask local commitを積み、family完了後も上位全taskを続ける。

## D4: 未実装runtimeの観測頻度を明確化する
- HTTP全般の入場は同時数/認証の境界で、agent観測の開始回数を制限しないことをRootが`runtime/http.rs`/`lifecycle.rs`で確認した。consumerの明示操作だけに依存せず、AC4の頻度境界をserverにも置く。
- runtime受理は全体8回/秒、同一runは250ms間隔以上。上限時は既定のBusyで追加IO/queue無し。既存Windowを再利用し、常時timer/pollを作らない。scope/DTO/owned Core契約/兄弟分割は変えず、未実装runtimeのbudgetを固定する。designの追加を独立R2で点検する。

## D5: 親統合は実run/通常restartとcurrent Vueの結線を確認する
- 全3子review完了後に親testを開始した。01のactual caller/HTTP/DOMの穴は02と03、02のVue/interactionの穴は03で閉じた。親はnative process→VT→core→actual owner/auth/API→served Vueと、stop/new run/通常server restartの非再利用を追加結合testで確認する。
- `agent-observation-family.spec.ts`を既存恒久UI configへ足す（UI13＋親1＝14browser）。private fixtureのJS/CSS asset照合を毎server起動に適用。停止中の再openはIO無し、通常保存workspace/pane UUIDを保持し、旧run409、新run/担当UUIDを再利用しないことを実DOMとbrowser応答で確認する。Node移行/互換ではない。
- 子で全server397/core73/web475と関連8DOMが成功し、Rust/source変更が無いため理由なく全体を二重に流さない。親正式外部testはcommitted独立targetで恒久UI64unit+14browserと同じserver binaryのactual runtime process smoke1へ絞る。core/runtimeのguard/全体回帰/独立smokeは各子記録から継承する。

## D6: architectureの初期化時点を実装に合わせて明確化
- Rootがowner/observation.rs::beginを直読し、owned probeはowner開始時に受け取るがTrackerは初回のactual Hub/current run検証後に生成することを再確認した。architectureの「run開始時にprobe/Tracker」をこの遅延初期化へ明確化した。未操作paneのproc IOを増やさず、current/owned/上限の設計を変更するものではない。公開protocolやproductコード差分無し。親cross/finalへこの文書差分も渡す。

## D7: local deliverと上位の残task継続
- 親全12AC・正式79・cross/fresh final zero・全子strict verifyを確認し、観測familyをlocal履歴へ着地する。mainへは未着地（feature branchのtask commits）で事後記録モードではない。remote無し・tracker none・backlog directory無しを確認。台帳は上位native tasks/progressへ観測の完了範囲だけ追記し、T7/T8全体や他OS/正式性能は未完了のまま。
- 各taskを含むfamily差分は基点0ca7fbfから計測する。途中push/PRをせず全移行の最後に履歴をそのままpushする利用者指示を優先し、leaf完了で停止しない。人間PRレビューは未実施。
