# 独立点検

## tasks R1
plugin_domain_tasks_doccheck: CHECK: ok/FINDINGS: 0。凍結scope・対象/依存/検証/ACと確認taskの内部一貫性を確認。

## タスク点検ログ

- T1 R1: plugin_domain_values_taskcheck CHECK: ok/FINDINGS: 0。strict current project/content/views、global UUID/main instance/anchor/各予算とterminal launch拒否を確認。domain23unique pass、workspace全target check成功（既存server test unused Duration warningのみ）、scoped clippy -Dwarnings/fmt成功。7single-policy negatives実named FAILED/exact SHA復元、復元後23pass。追加探索0。

- T2 R1: plugin_domain_plan_taskcheck CHECK: ok/FINDINGS: 0。pure AppEdit/plan_app、同tab anchor/close時削除と再配置/UUID保持/予算、Deserialize無しでordinary Editからのapp admission迂回を防ぐことを確認。domain31unique（新7unit+1compilefail）pass、4negative指定FAILED/exact復元、workspacecheck/clippy/fmt成功。初回clippy late-initはt2-clippy-initial.logへ保存しmatch式に修正。追加探索0。

- T3 R1 [must]: 保存monitorがReplaced+cleanup failureをHub返却前にfault通知すると、実extension workerのController停止がSource公開を追い越し保存済Docが反映されない。公開前faultをReplacedでは保留してHubへ責任を移し、caller不在はmonitorがfaultする。実Hub/実cleanup回帰と変更前FAILEDで修正検証する。[conv:-]

- T3 R1修正: Replacedのfault責任を実Hubへ転送し、Source公開後に通知。receiver不在はmonitor、受信後Hub喪失はState Guardが担当。実Hub+actual rename/foreign cleanup+実Controller退役interleavingの変更前named FAILEDを保存し、修正後9unique pass。追加2single-policy negativesも指定FAILED/exact SHA復元（T3累計7）。

- T3 R2: plugin_domain_storage_taskcheck CHECK: ok/FINDINGS: 0。前mustのfault責任転送/公開順と実Hub回帰/receiver不在を再確認。9unique storage pass、T3累計7negative指定FAILED/exact復元、workspace alltarget/clippy lib -Dwarnings/fmt成功。追加探索1（子累計1）。

- T4 R1: plugin_domain_hub_taskcheck CHECK: ok/FINDINGS: 0。terminal-only slots/launch、domain総数予算、app閉鎖/reanchorと公開後cleanup失敗反映/未公開rollbackを確認。panes18/storage9/owner4=31unique server pass、新4単独testと4negative指定FAILED/exact復元。clippy lib -Dwarnings/workspacealltarget/fmt成功。追加探索0（子累計1）。実app admission/APIは03へ。

- T5 R1: plugin_domain_source_taskcheck CHECK: ok/FINDINGS: 0。Doc/revision同lock/actual Arc/expected revision/fence、保存前枯渇拒否、Registry先行→Doc→guard外通知、project/view実anchor metadataとdisplay current projectを確認。最新panes21/display6/storage9の36unique pass、T4 owner4と合わせserver40/domain31は子累計71。6negative指定FAILED/exact復元、workspacealltarget/clippy/fmt成功。追加探索0（子累計1）。

- T6 R1: plugin_domain_vue_taskcheck CHECK: ok/FINDINGS: 0。strict current DTO/terminal購読・入力境界/real display anchor保持/app非Terminal mountと資源回収を確認。Vue267/browser7uniqueとnegative後new2再pass、native31+server124（123+修正fixture1）を合わせ子429unique。5negative指定FAILED/exact source+dist復元/positive release再build、型/全consumer/fmt成功。初回No tests foundは検出数に含めない。追加探索0（子累計1）。03/05未結合を明示。

- cross R1: plugin_domain_cross CHECK: ok/FINDINGS: 0。T1〜T6のactual保存/同期publication/terminal-only所有/Doc-revision lock/project-metadata/UUID-anchor-予算/Vue対象分離/FrameHost ownerの横断整合を確認。03/04/05は凍結した後続。

## 最終独立review R1
plugin_domain_final: CHECK: ok/FINDINGS: 0。実装と独立したfresh contextで全子差分と正式記録を点検。429固有test/33負対照/external smokeと03〜05・親へ残す穴を照合。解消済T3 mustは重複計上しない。rootもcoverage12/gap0とcurrent保存/権限・未結合責務を照合済み。
