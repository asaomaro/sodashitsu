# レビューガイド: display runtime / 現在設定と実画面

## 変更概要 / 目的
現在の拡張display coreをnative実Serverへ接続した。固定成功adapterを置かず、実run/scope/現在document/画面leaseとTargetへ権限・表示・本文・操作を結ぶ。子02はservice/IO/transport単独の受入で、固定renderer/served Vue/full SDK全結合は03/04/親に残る。

## 処理フロー
```mermaid
flowchart LR
    Save[Hubの受理済み保存] --> Scope[実Registryの同期公開]
    Scope --> Doc[現在documentの公開]
    Doc --> Watch[watch通知]
    Request[拡張 / 実画面] --> Authority[現在Authority / Workspace]
    Authority --> Fence[同一Sourceのfence]
    Fence --> Model[有限Model / Target / policy / grant]
    Model --> Accept[実queue / Sinkの同期受付]
    Accept --> Notify[guard外のnotify / flush]
    IO[単独Preferences worker] --> Commit[共有poolと実commit / settlement]
    Commit --> Policy[同Model lockでpolicyとscript回収]
```

## 重要ポイント / 主要な変更箇所
- `crates/server/src/runtime/panes/source.rs:92`: Hubが保存後の唯一のpublisher。Registry→documentの過渡期をpublishing fenceで拒否し、古いHost watch/管理前の再publishを撤去。停止中の受理済み保存完了だけは現在documentへ反映する。
- `crates/server/src/runtime/displays/screen.rs:8`: lock順は実Registry→現在Source→Model。author bodyの無関係な複製/権限の別真実を持たず、実slotのcapability/ready/grantを最後まで照合する。
- `crates/server/src/runtime/displays/settings.rs:338`: 単独queue8/共有IO pool2。strict現在schema、stable FD/現在target CAS、実commit直前grant/source、no-op bytes/mode保持。callerの観測取消でIOを捨てない。即時/期限後panicもIO自身のActualGuard/settlementからFaultへ伝える。
- `crates/server/src/runtime/displays/settings.rs:563`: 実置換のeffectとcleanupを失わず、新policy/現在documentとscript faces/view queue回収を同Model lockで公開。後片付け未完/結果不明は正常終了へ丸めない。
- `crates/server/src/runtime/displays/body.rs:80`: 全体4/接続2のpermitはactual Body Dropまで保持。各16KiB chunkで実grant/owner/Target/policy/同Sourceと**受付時subscription UUID**を照合する。購読置換/解除→再登録で旧readを復活させない。
- `crates/server/src/runtime/displays/delivery.rs:178`: Outboundは作者本文を保持しないtoken。poll_ready後、最後の現在guard内で実Sinkのstart_sendを一度受け付け、flushは外。data_jsonの整数精度とouter escaping budgetを維持し、受け付け済みbytesの遡及削除を装わない。
- `crates/server/src/runtime/displays/journal.rs:173`: known IDを同sessionと完全intentへ一度だけ結ぶ。再実行しない。32件/終端5分、pending非evict。Ticketの実終端Instantを使い、結果観測で寿命を延長しない。結果へ作者data/intentをechoしない。
- `crates/server/src/runtime/ws.rs:349`: actual physical leaseがview/rateを所有。metadata/data一窓・3秒ACK・旧subscription拒否とDrop、native入力予算を追加。既存PTYのglobal1 ACK/公平選択/入力/resize所有は別のまま維持する。

## 検証 / 残る範囲
現在server156＋不変更host46の202 unique、minimal/static、全重要taskcheck/cross、実保護の負対照を保存。committed外部e82c537の独立release targetでservice58/既存runtime-PTY16/実Rust-Node controllerの3入口GO。最終fresh review R1は別contextで指摘0件。

固定page/CSP/MessageChannel/無害化/作者JS/navigation/focus、served Vueの操作と実SDK作者からの全結合は親へ残る。CLI/TUI/desktop/media・高度配置、他OS実機と正式PSS/RSS/CPU/latencyは未受入。初回引継ぎ・旧互換reader・自動converterは追加していない。
