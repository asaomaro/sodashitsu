# レビューガイド: native無効化状態

state.rsはprivate String key集合と厳密な単一current schema。parser128KiB/depth3/nodes259、key137bytes/disabled256/known1024。clone/IO前の入力検査とunknown projectの有限retentionが中心。

store/state.rsはmissingだけ空で初期化し、既存corrupt/未知schemaはStateInvalidで非上書き。BOMを除去しない。writer/worker/atomic/settlementの所有は維持した。controller/actions.rsとreconcile.rsは同じString keyを使い、screen権限・disable受付時失効・起動直前再確認を維持する。

不正記録の自動修復分岐だけを戻す負対照は再buildで101、exactbytes復元後0。初回通常pipelineと負対照が重なったため、復元SHAを前後に検査したt1-restored-*の52試験とreleasepeerだけを受入に使った。外部committed8入口も成功。

config/approval/launch/raw_json、製品統合/他OS/正式性能は後続。途中push無し、次leafへ継続する。
