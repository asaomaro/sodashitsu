# Rust移行の段階受入

全体の正典は[requirements](../../.aidev/works/20261114-rust-migration/requirements.md)と[tasks](../../.aidev/works/20261114-rust-migration/tasks.md)。準備や独立libraryの検証を、稼働server/製品全体の完成として扱わない。

| 段階 | 範囲 | 状態・根拠 |
|---|---|---|
| W0 / T1 | 契約・機能・基準入力 | 準備受入済み（20261114-contract-baseline-inventory）。WS285method/1140params、全578入口、590source hash。[台帳](contracts.md)・[性能条件](performance.md)。serviceのauth/response/eventsは未取得、formal比較未実施 |
| W1a / T2 | binary codec / frame-inspect | 独立実装と旧oracle decode288/encode12を検証済み。[証跡](../../.aidev/works/20261114-binary-frame-compat/test-result.md)。全体T2へ受入反映済み。server接続の完成ではない |
| W1b / T3 | terminal/PTY採用試験 | 有限端末state（属性/mode/query/metadata）、133case×2幅profileのactive projection/応答/metadata一致、50pathを検証済み（20261114-terminal-query-metadata、全体242tests/外部13smoke/独立最終review指摘0）。[制約](../terminal-core.md)。明示Owner/Replicaの応答役割をlibraryへ追加し、133case×両幅で状態/metadata一致とReplica応答抑止、checkpoint/reset維持を検証（20261114-terminal-response-role）。Linuxのopt-in raw PTY adapterを独立実装し、実TTY/制御端末/byte往復/pixel/逆圧/停止・FD回収を検証（20261114-pty-linux-adoption、[契約](../pty.md)）。継続live/UTF8 decoder/役割の製品結線/追加ANSI/history wire/images/PTY統合/他OS実機は未完了。[engine予備比較と改善](terminal-engine-memory.md)で16byte Cellへ切替。履歴32端末は旧Rust約525→新約361MiB（約31%減）、固定rich条件も改善。serde330/default142/既存133×2・50pathの互換を維持。正式性能/live/PTYは未判定 |
| W2a / T4 | extension host | line/process/launch/flow/request/logのlibrary、明示policyの受信rate結線と実Node/native fixtureを検証済み。設定schema/root探索・digest・approval/disabled storeを実装。[独立検証](../../.aidev/works/20261114-extension-config-approval/test-result.md)は全体142tests/外部10smoke成功。JS値正規化と応答builder、実Node/native往復を追加。[境界検証](../../.aidev/works/20261114-extension-json-boundary/test-result.md)は全体156tests/外部11smoke成功、独立最終review指摘0。opt-in Linux controllerの承認/scope/起動直前再確認・restart・pump/Ports・保存追跡・maintenanceを実装。[controller検証](../../.aidev/works/20261114-extension-host-controller/test-result.md)は全体206tests/外部12smoke成功、最終reviewのmust1を修正し再review指摘0。20261114-linux-process-spawn-ownershipで登録失敗前からのstd Child所有を修正し、3段階の失敗/安全cleanup付き負対照/所有失効を検証。実サービスrouting/長時間処理の非同期結線、package導入は未完了 |
| W2b / T5 | JS/native package | 未着手 |
| W3a / T6 | domain/persist/auth/read-only server | [純粋session domain](../session-domain.md)を追加（329case、2明示JSON境界差、固定予算）。保存IO/復元/domain mutation/auth/transportとの結線は未完了。 共通persist library（有限read・取消/commit・atomic replace・協調lock）を先行実装。[独立検証](../../.aidev/works/20261114-secure-file-transactions/test-result.md)は全体121tests/外部9smoke成功。domain/store結線・auth/serverは未完了 |
| W3b / T7 | PTY所有/更新/再接続 | 未着手 |
| W3c / T8 | agent/graph/usage/ask/display/schedule/workspace/remote | 未着手 |
| W4 / T9 | CLI/TUI機能群 | 診断CLIのみ。製品のCLI/TUIは未移植 |
| W5a/b / T10 | native desktop / WebView | 未着手 |
| W5c / T11 | media / Python接続 | 未着手。既存Python維持方針 |
| W6 / T12 | 統合・OS・性能・配布・切戻し | 未着手。計画停止は方針承認済みだが稼働適用未実施 |

参照元はHEAD `176b20258b2082fa92b70abebc07e08e3023caef`の原典source。初回稼働distとの同値やformal性能は推定しない。途中pushせず、検証/点検済みtaskごとのlocal commitを保ち、利用者判断が必要な場合以外は次の未完了taskへ継続する。
