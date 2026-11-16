# 独立点検

## tasks R1
plugin_contract_tasks_doccheck: CHECK: ok/FINDINGS: 0。四実装taskと確認task、対象/依存/検証/ACの内部一貫性を確認。

## タスク点検ログ
- T1 R1: plugin_values_taskcheck CHECK: ok/FINDINGS: 0。current Register/AuthorResult/Id/operation値、12unit+2compilefail=14unique、6single-policy negative named FAILED/exact SHA復元、復元後14pass、clippy全target -Dwarnings/workspace全targetcheck/fmt成功。encoded budgetと認可/OS資源を区別。追加探索0。

- T2 R1: plugin_call_values_taskcheck CHECK: ok/FINDINGS: 0。8新unit＋2新compilefail、T1込み24unique pass。5single-policy negativesで指定FAILED・exact SHA復元/再24pass、clippy全target/fmt成功。opaque target parseと認可を分け、各UUID/登録版を生成し直さず保持。追加探索0。

- T3 R1: plugin_admitted_declarations_taskcheck CHECK: ok/FINDINGS: 0。実admit後のkey/digest/main/viewをreadonlyに固定。host lib46＋runtime20＋新3=69unique成功、3フィールド負対照の実process指定FAILED/exact復元。assert失敗は所有processをstop/reap後に伝播。clippy対象lib/new test -Dwarnings、workspace全targetcheck/fmt成功。追加探索0。

- T4 R1: plugin_owned_call_taskcheck CHECK: ok/FINDINGS: 0。typed Display/App metadataと実run/key/Registry pane/defaultStale hook、各試行once/実sendのみ/Full固定target再検査/unsent通知を接続。host lib52/runtime20/admitted3/actual native peer1=76unique、pure24を合わせ子100unique。6guard negatives指定FAILED/exact復元、workspace全targetcheck/clippy lib+newtests -Dwarnings/fmt成功。actual weak-link/processへ64KiB超とu64maxを配送/照合/実reap。初回のtest namespace/mutable queueのcompileエラーはt4-initial-compile.logに保存し訂正。追加探索0。

- cross R1 [must] AppCallもDroppableであり、outbox容量退避/新規Droppedがmetadataを黙って捨てるため未送信通知が無い。T6で全投入経路のmetadata観測とfixed ID通知へ修正する。[conv:-]

- T6 R1: plugin_outbox_reclaim_taskcheck CHECK: ok/FINDINGS: 0。変更前eviction/rejectionの2named FAILED保存、metadata所有即通知/全pump投入/成功ACK区別を修正。3single-policy negatives指定FAILED/exact復元、host56+3+1+20+flow9=89unique/純粋24込み子113、clippy/fmt/全consumer check成功。追加探索はflow anchor不足1（子累計1）。

- cross R2: plugin_contract_cross CHECK: ok/FINDINGS: 0。T6による全outbox投入経路・metadata即時回収・ACK区別と前回mustの解消を独立再確認。

## 最終独立review R1
plugin_contract_final: CHECK: ok/FINDINGS: 0。実装と独立したfresh contextで01-contract全差分・要件/設計/予算/authority/所有/lock/実検証主張を確認。既に解消したcross指摘はreview件数へ重複しない。rootもcoverage12/gap0とproducer責務/後続未結合を照合済み。
