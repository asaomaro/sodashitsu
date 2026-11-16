# 決定記録

## D1: 親のconsumer境界を継承する
依存01-installは97bf060でreview済み。T4はformal test/review工程で消化しcoding承認時は未チェックでよい。T1–T3のtaskcheckとcross/fresh reviewは別途実施する。実server/現在grantの横断結合を子の単独検証へ混ぜず、親testで実行する。各task local commit、途中pushなし。根拠は親tasks/architectureとprotocol-subtask。
