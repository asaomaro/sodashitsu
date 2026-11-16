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

## 最終review R1
fresh context sdk_final、CHECK: findings / FINDINGS: 1。要件/価値/正確性/規約/保守性を全差分で確認。
- [should] 異常cleanupで未解決要求数を0と断定しない。Cleanup::dropはpendingが残るcoordinator異常やfinish取消でもunresolved:0を返す。既存private試験もunresolved:1のfinishを途中dropするため既知の未解決数を失う。既知値を保持し取得不能は不明として区別する。 — 根拠: crates/extension-sdk/src/runtime.rs:429 [conv:-]

### T2再開点検
- T2 R2: sdk_runtime_taskcheck、CHECK: ok / FINDINGS: 0。最終R1修正のOption件数/guard同期capture/未poll・途中drop・不明の3経路、docs/specを独立再点検。T2の上限2roundは消費済みとして維持。

## 最終review R2
同じ独立review context sdk_finalが04d1f62→eec427cの修正差分だけを再点検しCHECK: ok / FINDINGS: 0。R1 should1はD13のOption/capture/3経路試験で解消。review承認の累計はmust0/should1/nit0（R2だけの0へ置き換えない）。rootの一次source照合/要件・価値・残scopeの点検とも整合。人間によるPRレビューは未実施（利用者指示により全体完了までpush/PRしない）。
