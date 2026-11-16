# 独立点検

## tasks R1
plugin_runtime_tasks_doccheck CHECK: ok/FINDINGS: 0。凍結scope/対象/依存/AC/検証入力・機械的consumer接続とT8確認taskを内部点検。

## タスク点検ログ

- T1 R1: plugin_runtime_api_values_taskcheck CHECK: ok/FINDINGS: 0。strict request/対象/版/選択参照、raw JSON文字列とu64、Debug非漏洩・認可分離を確認。新9unit+2compilefail/既存込み35unique pass、6single-policy negatives指定FAILED/exact SHA復元→再35pass、clippy全target -Dwarnings/workspacealltarget/fmt成功。追加探索0。

- T2 R1: plugin_runtime_catalog_taskcheck CHECK: ok/FINDINGS: 0。実admitted宣言/context・現在binding・same-session grant・Registry→Doc→Modelと競合/encoded予算を独立点検。134unique server lib、7負対照指定FAILED/exact復元、clippy/workspacecheck/fmt pass。

- T3 R1: plugin_runtime_journal_taskcheck CHECK: ok/FINDINGS: 0。bounded accepted intent、actual session/domain/read-only known ID、deadline/retention/rate/delivery段階とunsettled保存・weak worker/joinを独立点検。142unique server lib、新8と10負対照指定FAILED/exact復元、clippylib/check/fmt pass。
- [must][conv:-] T4 R1 plugin_runtime_config_taskcheck: 通常topologyのapp削除/移動、view削除/reanchor、workspace削除が構成admissionを迂回する（panes/topology.rs::State.edit、hub.rs::Operation::Remove、http.rs::workspace_operation）。対応: pure plan後/IO前のprotected集合比較とworkspace guardをactual Hubへ追加。guarded closeはview付きterminal anchorも許可。実session-only HTTP regressionと二つの保護の修正前相当negative指定FAILED/exact復元、実grantへ旧3fixture更新後153unique union pass。修正差分をR2へ。

- T4 R2: plugin_runtime_config_taskcheck CHECK: ok/FINDINGS: 0。通常Hub入口のapp/view保護と正規guarded close・実HTTP regression・actual grantへ更新したfixtureの修正差分を再点検。153unique union pass、12single-policy negatives/exact復元、clippylib/check/fmt pass。

- T5 R1: plugin_runtime_delivery_taskcheck CHECK: ok/FINDINGS: 0。actual register/key/version、固定AppCallのfinal send/結果・single journalと未送信/送信済旧版・opaque/u64を独立点検。163unique server union＋pure36、12valid selected negatives/exact復元。補助foreign局所negativeのgreenは数えずD8/raw記録。T6/lifecycleとT7/full HTTP、04/05/親は未完了。

- T6 R1: plugin_runtime_lifecycle_taskcheck CHECK: ok/FINDINGS: 0。weak Source/status ownerのstamp/失効/join、actual display.setのinstance参照と既存Model/frame/body回収、bounded index/ordinaryface維持を独立点検。169unique server lib、新6/8negative指定FAILED/exact復元、clippy/check/fmt pass。
- [must][conv:-] T7 R1 plugin_runtime_http_taskcheck: 動的Path decodeとraw URI policy不一致によりencoded operation名でpreflight/上限がずれる（http/apps.rs::policy/plugin、http.rs::router/admit）。対応: semantic固定三ルート＋internal enum、app namespaceの非正規POST早期404。encoded actionの未完了TCP/認証済short/70KiB本文を実回帰確認。R1修正前相当の二file変異で指定FAILED/bytes SHA exact復元→再positive、176unique serverpassとclippy/check/fmt。修正差分をR2へ。

- T7 R2: plugin_runtime_http_taskcheck CHECK: ok/FINDINGS: 0。固定ルートと同一policyによる事前認証/本文上限、encoded path早期拒否、実TCPと認証済短文・70KiB回帰を再点検。176unique server＋pure36 pass、11負対照/指定FAILED/exact復元。全体cross/正式test/fresh finalは後続。

- cross R1: plugin_runtime_cross CHECK: ok/FINDINGS: 0。9de6e4a..4042a50の全7taskをまたぐactual権限/Source/構成保存/固定配送/結果/失効/停止とHTTPの不変条件を独立点検。task単独の解消済指摘を再集計しない。

## 正式review R1: root一次照合
- requirements/designと子scopeを照合。AC1/2/4/5/6/I2のruntime producer、AC3表示回収producerを確認し、SDK/CLI/UIの全結合を本子の完成と偽っていない。親12ACは未完了のまま維持。
- actual CallerGrant/ConnectionGrant、Registry→Source→Model→Journal、immutable targetとactual enqueue/作者完了の区別、owned Hub IOのeffect/cleanup、weak worker/joinを実コードで確認。ordinary topology迂回修正とHTTP固定六入口を確認。
- 価値/規約: 不要PTY/旧reader/別app永続台帳無し、caller取消で保存を放棄しない。原repo/実state不変更、Node拡張とRust処理方針、CPU/PSS未測定明記。外部smokeは現在committed製品/独立target、恒久22設定exact復元。66負対照と補助green/重複実行を区別。
- 現在API手順とwalkthroughを追加。docsのapp.register返却fieldを実コードのkey/version/changedへ照合。完成SDK/CLI/VueやOS sandboxとは記載しない。root照合の未解決指摘0。fresh finalの結果は後続追記。

- fresh final R1: plugin_runtime_final_review CHECK: ok/FINDINGS: 0。9de6e4a..4042a50と現在手順/正式試験/walkthroughを別contextで点検。未解決must/should/nit=0、後続04/05/親の結合穴を維持。
