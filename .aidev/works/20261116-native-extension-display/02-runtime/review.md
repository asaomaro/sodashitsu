# 独立点検

## tasks R1
display_runtime_tasks_doccheck（別context、子tasksだけ）: CHECK: ok / FINDINGS: 0。CLI report済み。7taskの直列依存とproducer/実service/後続rendererの境界、T7のtest/review消化を確認。rootがT2のgrant表記を登録allowと明確化した（実ConnectionGrantはT3/T5/T6の画面側で検査する）。

## タスク点検ログ
- T1 R1 / display_source_taskcheck: CHECK: ok / FINDINGS: 0。CLI report済み。現在Source/一度だけbinding/保存後同期scope/期待Arc/lock順・Host旧watch撤去・停止中保存所有/実fixture Busyを独立点検。82 unique/staticと5負対照の指定FAILED/exact SHA復元を確認。
- T2 R1 / display_broker_taskcheck: CHECK: ok / FINDINGS: 0。CLI report済み。実Broker/Ports/owner/Target index・guard順とSource公開中fence・worker/回収/通知の寿命を独立点検。87 unique/static/minimalと5負対照の指定FAILED/exact復元を保存。send/view等はT3以降へ未実装のまま引継ぎ。

- T3 R1 / display_view_taskcheck: CHECK: ok / FINDINGS: 0。CLI report済み。HEAD724c628からのT3差分を独立点検。物理lease/finite queue/整数data_json/最終Authority→Source→Model grant guard/弱参照・Dropと143 unique/static/minimal・7負対照を記録。HTTP/WS consumer/Prefsは予定どおりT4〜T6。
