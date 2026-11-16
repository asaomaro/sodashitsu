# 決定記録

## D1: 親のconsumer境界を継承する
依存01-installは97bf060でreview済み。T4はformal test/review工程で消化しcoding承認時は未チェックでよい。T1–T3のtaskcheckとcross/fresh reviewは別途実施する。実server/現在grantの横断結合を子の単独検証へ混ぜず、親testで実行する。各task local commit、途中pushなし。根拠は親tasks/architectureとprotocol-subtask。

## D2: 親結合試験の操作結果を現仕様で観測する
T3でHTTP戻り値・journalの追加照合が必要になり、rootがruntime/http.rsと既存extension_controlsを直読した（unplanned lookup 1）。新しい受付契約を推測せず、古いdigestは受理HTTP200後に既知operation IDのrejected/effect noneで判定する。偽connection IDの負ケースと実screen()の正ケースを分け、固定true grantは使わない。試験はこの子ではcompileのみ、親testで実行する。
