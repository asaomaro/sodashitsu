# 点検記録

## 上流点検
requirements R1: CHECK ok / FINDINGS 0。researchで両言語を合わせたfile見積/所有が増え、D2に従い承認を取り消してRust/Nodeを独立workへ分割する。Node SDKはnative親T7に残す。
requirements R2: CHECK ok / FINDINGS 0。Rustだけの現在workと、後続Node SDK/native親T7の残scopeを独立再点検。上限2roundは据置き。

design R1: should3。未定義の公開CancelledBeforeSend、next_eventの返却/終了、Command/Pending/writer間のslot ownerを指摘。report3後、dropは内部取消のみ・event Result<Option>のterminal通知/排出・request slotはCommand→Pending/responseだけ、writerはbyte permitだけと明記。

design R2: should1。終了後event排出とClosed前のqueue回収の表現が矛盾。report1後、Closedは実IO終了、eventはSessionへ残してnext_event排出/Session破棄時だけdrop、caller Futureのresponse envelopeも外のownerと明記。design点検は上限2roundを維持し第3roundを作らず、修正文の独立再点検は未実施としてarchitecture/最終reviewへ引き継ぐ。
architecture R1: CHECK ok / FINDINGS 0。Command/Pending/writerのslot・byte、data/IO終了、gateCAS、図/本文を独立点検。design R2後のdata/IO訂正は構造の新しいownership表で確認、最終reviewへも引き継ぐ。
tasks R1: CHECK ok / FINDINGS 0。4task/8AC/依存・重要点検と実pipe/実peerの分担を独立確認。

## タスク点検ログ
- T1 R1: 別context sdk_codec_taskcheck、CHECK: ok / FINDINGS: 0。workspace/共有JSON/SDK codec・framer/producer往復と規約を点検。

- T2 R1: sdk_runtime_taskcheck別context、CHECK: ok / FINDINGS: 0。固定IO owner/gate/permit/期限/event/実joinを点検。

- T3 R1: sdk_stdio_taskcheck別context、CHECK: ok / FINDINGS: 0。OwnedFd/AsyncFd/unsafe境界、flagsとclaimのconstructor失敗/両owner終了、実pipeを点検。

- cross R1: sdk_cross別context、CHECK: ok / FINDINGS: 0。T1–T4の方向別codec/owner/stdio/実peer・docs・恒久smoke結線を横断点検。T4は事前方針どおり実例/tests/docsだけをcrossへ集約。
