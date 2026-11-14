# 決定記録
- D1: 全体W0の準備を独立workとして完結させる。source検証済みschemaとserviceの意味を混同せず、未知列はnull/unmappedとして残す。
- D2: 既存予備baselineはwarmup5秒/sample30秒×3。design指定のformal60秒/180秒×3、1/9/32panes、load/latency30回とは別物。今回はformal条件・採取ハーネスの固定が目的で、新旧比較はRust server成立後のW6。
- D3: 基点810a53aから現在の線形branchを維持。task単位commit、途中pushなし、完了後も次workへ進める。
- D4: T4はtest/review/deliver工程で消化する。T1–T3をそれぞれ検証・独立点検してcommit。W0のformal性能比較実施ではなく準備の完了だけを全体台帳へ反映する。

- D5: T3で再利用可能なLinux read-only collectorを追加し、PSS/RSSを混同せずCPUの単位とPID identityを検査する。新しいprimary調査としてkernel proc docsとproc_pid_statをrootが直読（unplanned lookup 1）。macOSのPSS collectorは未検証、条件/資料だけで比較可としない。
- D6: hash参照するfixtures/予備evidenceとtest-result/designの改行をgitattributesで保存し、OSのcheckout改行変換で証跡hashを変えない。過去の測定原本は書き換えない。
- D7: 正式なsampleは1秒のabsolute deadlineで採取する。read/scheduling jitterは500msまでを明示し、それを外れる生データや600秒warmup等を同条件として比較しない。測定窓/roleの適格性だけを検査し、性能予算そのものは変更しない。loadは16秒replayとdrain完了までの採取窓を必須にする。
- D8: T3の明示stageにPython生成cacheが混ざったため、履歴を書き換えず追跡除外用の追加commitで修正する。作業中cacheは残し、.gitignoreで以後の混入を防ぐ。製品/測定コードは不変。
