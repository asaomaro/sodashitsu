# レビューガイド: Vue display consumer

現在のClientでdisplayイベントを一度decodeし、metadata反映/実port handoff後にACKする。reply受信時の同期Pending.applyで次のordered packetより先にsubscription/readyを確定する。

DisplayClientは現在subscription/face instance、全体2つのbody→blank→ready→render処理を所有する。local開閉はface ID、body/RPC/portの失効はid/versionに結ぶ。DisplayOperationsはaccepted intentとknown IDをdialogより長く保持し、有限回のreadだけで観測する。

DisplaySurface/Frameは既存TerminalPaneのrun key/refを保持して横へ置く。scriptは明示gesture/親DOM観測/cooldownを要求する。設定は現在versionの確認後に一度だけ変更し、結果のeffect/cleanup/不明をそのまま示す。

主な入口: web/src/client.ts、display-client.ts、display-operations.ts、display-focus.ts、components/Display*.vue。SDKの現在closed/action通知検査とRust/Node例、親用real browser試験も含む。

子は単独consumerと例の契約まで。actual認可/SDK/served Vue結合は親の3E2E/全smokeで確認する。test-result.mdと各task raw証拠を参照。任意scriptのOS資源隔離、正式性能/他OS、残nativeは未完了。

T10: 共通controlは80ms送信ペースを維持し、display_subscribe/frameの実送信後にだけ送信tailを解放する。replyは元request/同期apply/5秒timeoutのまま32保留枠を所有する。非displayの元のPromise順序は保持する。これで遅いdisplay受信がPTY unsubscribe送信を止めない。親初回失敗・修正・負対照はtest-resultとT10rawへ記録。
