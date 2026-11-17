# 点検記録

## tasks R1
artifact_runtime_tasks_doccheck: CHECK: ok / FINDINGS: 0。凍結runtime範囲／3重要taskと後工程T4／依存の内部整合を確認。

## タスク点検ログ
- [must] T1 artifact_runtime_admission_taskcheck R1: 現在値だけのTarget検査ではproject A→B→A／script true→false→trueがwatch coalescingや100ms sweep前に起きると旧entry／pending openが再有効化する。targets.rs:72。report後、修正前3caseのactual runtime FAILEDを採取し、Sourceのinstance別の所有変更世代と現在script設定versionをTargetへcapture／最終照合する。Src fingerprintは固定32byte＋epoch、永続保存せず通常focus／label変更では進めない。修正／負対照後R2へ。[conv:-]

T1 R2 artifact_runtime_admission_taskcheck: CHECK: ok / FINDINGS: 0。R1 must解消と修正差分だけを点検。instance別Source世代／実Display設定versionで往復変更・IO中失効を保持し、通常label等で世代を維持。Core joinまで通常／panic-abort cleanupがStateFilesを保持。16runtime＋別Source/Hub21のscoped PASS、6負対照／exact復元後16再PASS。

T2 artifact_http_taskcheck R1: CHECK: ok / FINDINGS: 0。stat後header前／pread後chunk前の現在再検査、Entry UUID、4streamとdrop／expiry／stop／strict bearer routeを点検。T3の隔離header／CSPと両SDK／全ブラウザは未結合と区別。23 scoped PASS／6実build負対照・exact復元後23再PASS。

T3 artifact_csp_taskcheck R1: CHECK: ok / FINDINGS: 0。成功・失敗応答の隔離header、script frameだけのsingle validated Host／scheme／artifact path、main／static維持、opaque／固定MIMEを点検。assets5＋実nativeHTTP1 PASS、6一保護負対照／exact復元。WebRTC未遮断を合格扱いせず、後続の実DOMと区別した。

cross R1 artifact_runtime_cross: CHECK: ok / FINDINGS: 0。Source／script世代→open/stat/read後の現在検査、entry UUIDとFD無しlease、stop／Core join／StateFiles所有、現在origin/pathと全応答CSPを横断点検。局所指摘は再掲せず、SDK／servedブラウザとWebRTC限界を未結合／非保証へ残した。

## 最終review R1
artifact_runtime_final_review（fresh/read-only）: CHECK: ok / FINDINGS: 0。3a7b532..0a0a8fe＋工程記録を親の現在要件／design／architectureと照合。actual run、Source/script往復世代、IO後guard、FD無しBody、GET/HEAD、限定CSP、Core joinとStateFiles leaseが凍結runtime範囲に整合。D6の非保証範囲はrequirements/design/docsへ反映。201／18負対照／外部2入口と未結合穴も確認。test/build/編集/外部照合無し。final review通算must0/should0/nit0、taskcheckのmust1を再計上しない。
