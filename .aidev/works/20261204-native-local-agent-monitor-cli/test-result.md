# 検証記録

## T1限定検証

`cargo test --release --locked -p sodactl --bin sodactl agent_monitor::` 新規4件PASS、compile込み16.770秒。unitはpure parsing/typed Reply/encodingのみで実HOME/state/サービスを読まない。rawはevidenceへ収録予定。actualCLI fixtureと正式結合は未実行。

## 未検証の穴

actualCLI契約fixture、正式committed別worktree、fresh final、strict、main統合は未完了。

既存agent_read 2件とgraph_reads 7件PASS。actualCLI4件はfixture側がHTTPヘッダー全体をlowercaseした後、uppercaseの固定cookieを比較して失敗した。送信cookieは正常で製品修正不要。rootの初回置換は整形済み行に一致せず失敗し、直後のCLI再実行も同じ未修正版だった（cli-v2ログを保持）。fixtureのヘッダー名のみcase-insensitive、値はexactへ修正した後に当fixture4件だけを再検証する。

actualCLI修正後4件全PASS（compile込み5.741秒）。新unit4+既存agent_read2+graph_reads7+実CLI4でunique Rust17件。既にPASSしたunit/既存試験は再実行していない。製品3fileはT1独立R1指摘0、追加fixtureはrootが全文読解。新機能なので全guard変異試験は追加しない。

T2はroot全文読解、Python ASTとsh -nをPASS。固定CLIのmain helpに3入口を確認。固定pairの識別はevidence/candidate.jsonへ一度だけ記録。正式runtimeはcommitted別treeで次に一度実行する。
