# rootの一次照合

- P1: 固定TS HEAD176b20258b2082fa92b70abebc07e08e3023caef、packages/cli/src/commands/ext.ts全文。list/reload/log/restart、完全key優先→一意id、曖昧は引数エラー。unsupported成功の旧互換分岐は継承しない。TS専用schedule CLIなし（cli/src全検索）。
- P2: crates/server/src/runtime/http.rs:462–478,488–550,1124–1125を直読。GET api/v1/extensions 空本文、POST api/v1/extensions/reload 空本文、POST log/restart application/json {key}。通常session。key空/640bytes超/非ASCII/control拒否。
- P3: crates/server/src/runtime/extensions.rs:260–330,357–373を直読。viewは {ready:bool,problem:null|string,extensions:[...],problems:[{scope:null|string,path,message}]}。拡張rowはkey,id,scope,configured_enabled,disabled_by_user,group_writable,decision,state,failures,run_id:null|string,digest,last_exit:null|object。reload/restart応答 {completed:true}。logは {key,lines:[string],dropped:u64}。queue受付後reply喪失はOutcomeUnknown。今回サーバー変更不要。
- P4: crates/sodactl/src/client.rs:option_pairs/server/http/response_bytes と machines.rs:276–296を直読。既存Server::connect/requestはSODA_SESSION→通常cookie、URL/CA/10s/no_proxy/redirect無し/retry無し/http1。Originは呼出し側で付与。response_bytesで非成功もbounded読取可能。
- P5: crates/extension-host/src/logs.rs全文。最大200記録行に未完carry1行を加えるため201行まで、各4096bytes、dropped:u64。受信済みstderrはcontrol/Bidiを?にする。出力JSONにも残るC1/Bidi/DELをescapeしてよい。
- P6: controller/model.rs:114–160。decision=eligible/disabled/pending/denied、state=running/backoff/failed/exited/over_limit/waiting。LastExit任意code/signal、run_id/at/reason。path/problemsは文字列。未使用のnested管理状態の完全再実装を避け、応答全体の有界strictJSONと実際に対象選択に使うkey/idの型・一意性を必須検査する。
- P7: 直近受入済みserver pairは .git/aidev-notification-fixtures/local-work-inspection-primary/candidate-t3-normal-v1/manifest.json (実在パスはroot確認)。soda SHA530d439f5bbb3d798e4634e98578dfff76f1db190f92400a73efa7c585b51b93。既存scripts/smoke_*の拡張fixtureを再利用し、サーバー/TUI/保存を全面再検証しない。

- P8: rootはregistration/mod.rs::identifier(229–238)を直読。実idは小文字英数字始まり、同英数字/_/-の1〜64bytes。CLIは共有関数を再利用し、存在しない非ASCII/長大idの新仕様を作らない。REFはkeyと同じ有界ASCIIで、先頭--の追加禁止は不要。
