# 検証記録：ワークスペースをまたぐ端末の未処理通知

## 状態

T1・T2の関連検証と独立点検を完了。結合受入・正式smoke・最終reviewは未実施であり、本workの受入を進捗台帳へ加算していない。

## T1 — protocol/server

rootがsourceを読み、実装担当のSTOP後に整形した。整形前freezeはt1-author-v1、整形後候補はt1-formatted-v1（1840 inputs、manifest SHA256 `055c91b1e91edd6b4fab1bcbe14639fa8683f8ed76dc2bfb09e99ea8b927ec0c`）。独立T1 R1は指摘0件。実行中はsource変更なし。

- `cargo fmt` — exit0、7.835秒。整形のためのsource変更として次のfreezeと区別。
- `cargo fmt -- --check` — exit0、8.633秒。 [記録](evidence/t1-fmt-check-v1.json)
- `cargo test --release --locked -p sodashitsu-protocol --features json notifications::` — exit0、33.254秒、関連通知21件pass/failed0。フィルターに一致しない他の試験を実施済みとしない。 [出力](evidence/t1-protocol-v1.log) [実行記録](evidence/t1-protocol-v1.json)
- `cargo test --release --locked -p sodashitsu-server --lib notification` — exit0、513.052秒（最適化build8分22秒、試験9.52秒）、関連33件pass/failed0。既存workspaceの通知、共有判断、横断の取得・解除・置換・ログアウト、global世代の零購読回収を含む。 [出力](evidence/t1-server-notifications-v1.log) [実行記録](evidence/t1-server-notifications-v1.json)

T1の重複を除くRust検証は54件（protocol21 + server33）。実行後にも同一source hash/modeを確認した。通常配布バイナリによる結合受入はT2以降であり、この数に含めない。

## 旧通常候補と今後の結合検証

旧通常バイナリは前workで検証済みのsoda/sodactlをSHA照合して保存した。新規buildではない。 [来歴](evidence/baseline-normal.json) 本workの新しい通常候補はまだ作成していない。T2の製品候補確定後にbuildし、実TTY・配布Vue・登録SSH先の回帰、旧通常候補の実アサート失敗と同じ固定正例の再実行、コミット済み外部worktreeの正式smokeを行う。

## T2 — 初回コンパイル

実装者STOP後、t2-author-v1を固定してroot整形（exit0、6.578秒）。t2-formatted-v1（1842 inputs / manifest SHA256 `4d04fd7f189648fbab9346b81f07957a3f7ab02a0292af6f0461470630996c4c`）で `cargo test --release --locked -p sodashitsu-tui` を実行したが、21.178秒、exit101。新規Inbox::replyのifブロックでbool返却後のセミコロンが欠け、E0308となった。試験はまだ実行されておらず、これを負対照や退行の実アサート失敗と数えない。 [出力](evidence/t2-tui-tests-v1.log) [記録](evidence/t2-tui-tests-v1.json) 実行後source hash/modeは一致。

## T2 — 修正済み候補

新規処理のコンパイル修正に加え、root一次点検で表示IDの衝突識別と解除応答の対象照合を補った（decisions D5/D6）。実装者STOP後のroot整形はexit0、5.000秒。t2-formatted-v2（1842 inputs / manifest SHA256 `a51f6976e3bb089b1e954a6afdb1a874986af6e19f8c860f08adebab10815a73`）で検証した。

- `cargo test --release --locked -p sodashitsu-tui` — exit0、72.383秒、全290件pass/failed0/ignored0（実試験2.45秒）。 [出力](evidence/t2-tui-tests-v2.log) [実行記録](evidence/t2-tui-tests-v2.json)
- `cargo fmt -- --check` — exit0、6.529秒。 [記録](evidence/t2-fmt-check-v2.json)
- T2独立R1 — CHECK ok / FINDINGS 0。検証後もsource hash/mode一致。

重複を除く現在のRust試験は344件（protocol21 + server33 + TUI290）。T1server/protocolの製品sourceにT2で変更はなく、全体試験を重複実行していない。通常バイナリと実PTY・配布Vue・SSHの結合、旧通常の実アサート失敗、正式smoke、cross/fresh finalは引き続き未実施。
