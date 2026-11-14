# 決定記録
- D1: 全体W0の準備を独立workとして完結させる。source検証済みschemaとserviceの意味を混同せず、未知列はnull/unmappedとして残す。
- D2: 既存予備baselineはwarmup5秒/sample30秒×3。design指定のformal60秒/180秒×3、1/9/32panes、load/latency30回とは別物。今回はformal条件・採取ハーネスの固定が目的で、新旧比較はRust server成立後のW6。
- D3: 基点810a53aから現在の線形branchを維持。task単位commit、途中pushなし、完了後も次workへ進める。
- D4: T4はtest/review/deliver工程で消化する。T1–T3をそれぞれ検証・独立点検してcommit。W0のformal性能比較実施ではなく準備の完了だけを全体台帳へ反映する。
