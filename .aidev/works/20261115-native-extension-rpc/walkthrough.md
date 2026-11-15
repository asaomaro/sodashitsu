# レビューガイド: native拡張RPC

旧UTF16/RawJson/ECMAScript値をRequest/Reply/Controllerから除去し、標準Valueへ直接切り替えた。旧型aliasや保存互換shimは追加していない。

重要な流れはarchitecture.mdの図を参照。processはOutputPacketを所有したままworker/handler完了を待ち、owned Valueへの変更でbyte permitを早期解放しない。controller pumpのside effectと送信前fenceを維持する。

- protocol/src/json.rsのvalidate: encodeと同じ構造walkを公開し、snapshot clone前にaggregate nodeを計数する。完全serialized byte検査はencode。
- extension-host/src/controller/model.rs: 個別pane depth46とaggregate node65536-64/4MiB、id/workspace所属を検査してからpublish。
- extension-host/src/controller/ports.rs: feature wrapper余白、owned closed通知は公開5項目へ絞る。pump.rsはscope変化後のreasonをValueへ置換し、重複keyを作らない。
- extension-host/src/request.rs/reply.rs: 所有id/params、厳密整数、内容を隠すDebug、完成応答のみqueueへ、LF一回課金。result欠落/nullと通知を区別。
- tests/controller_runtime.rs: 秘密fieldを含むclosedがscope外へ漏れない試験。minimal化を外すと101、完全復元後0の生出力を保存。

native unit77件、Rust/Node隔離peer4種類、静的検査と外部committed7入口smokeを実施。config/approval/state/launchとprotocol旧moduleの撤去、実サービスと全製品統合は後続で、正式性能未測定。local task commitを維持し、途中pushはしない。
