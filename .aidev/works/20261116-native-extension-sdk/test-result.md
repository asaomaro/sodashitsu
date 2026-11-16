# 検証記録

## T1
- SDK codec 6、protocol 14の計20件通過（t1-test.txt）。現在hostのrequest parser/reply producerとの往復、8MiB−1受信境界/default4MiB維持、None/null、redacted diagnostics、UTF8/CRLF/EOF/poison/depth/nodesを確認。
- workspace all-targets clippyはtest-support無しで既存server extension_runtime.rs:11のDuration unusedに失敗（t1-clippy.txt、HEADにも同importが存在）。製品検証のtest-support付きworkspace all-targetsは通過（t1-clippy-supported.txt）。fmt check通過。
- defaultを最大8MiBへ誤変更する単一変異をactual cargo testで再buildし、input_and_output_exact_and_over_budgetsが失敗（t1-negative-default.txt）。元bytesを復元しSHA256 `2aa53b2895c5de5ecb311d10bb56a6256b922446154f608deea68d4f7984449d`一致、再build正対照通過（t1-positive-default.txt）。
- runtime/stdio/実製品peerはT2以降、まだ未検証。
