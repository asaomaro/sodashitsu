# 検証記録（進行中）

## T1: strict schema / active screen / 限定state
- positive: `cargo test -p sodashitsu-agent-observation`、22 passed / 0 failed。生出力は`t1-positive.log`。`cargo fmt -- --check`成功。
- actual LiveSessionへVTをfeedし、空composer/working timer/permissionの正の推定、typed prompt/別cursor/footer欠落/引用/transcript/auth/error/中断/不正timer/矛盾/他kind/旧history/OSC/alternate/sync/width/wrap/画面範囲/combining byteを確認した。
- strict request/replyのunknown/missing/duplicate/array/UUID/nil/別実体/time/version/enum整合/秘密フィールド拒否、上限、鮮度の半開区間を確認した。
- compiled negative 12 logical/12 variants。各1か所だけ変異し`cargo test -p sodashitsu-agent-observation <完全test名> -- --exact --nocapture`で実build、指定testのFAILED/exit101を確認、finallyでsourceの元bytes/SHA-256を完全復元。生出力は下表のlog。変異後にnormal buildで22 positiveを再確認した。

| Guard | 生出力 |
|---|---|
| canonical UUID | [canonical.log](negative/canonical.log) |
| strict request fields | [request-fields.log](negative/request-fields.log) |
| status/agent整合 | [status-agent.log](negative/status-agent.log) |
| state/evidence整合 | [state-evidence.log](negative/state-evidence.log) |
| version/expiry | [expiry.log](negative/expiry.log) |
| half-open freshness | [freshness.log](negative/freshness.log) |
| actual combining byte budget | [screen-bytes.log](negative/screen-bytes.log) |
| active buffer | [active-buffer.log](negative/active-buffer.log) |
| 未確定sync描画 | [sync.log](negative/sync.log) |
| 無一致unknown | [no-match.log](negative/no-match.log) |
| 引用/auth/中断veto | [veto.log](negative/veto.log) |
| busy/permission矛盾 | [contradiction.log](negative/contradiction.log) |

初期check時のjson feature未指定によるcompile errorと、tests file作成前のfmt errorは開発途中の失敗でありnegative件数に含めない。実PTY/proc/Tracker、actual認証/HTTP/DOM、外部target恒久smoke、最終reviewは未実施で、T1の合格だけではこの子/親ACを完了にしない。
