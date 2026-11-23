# 調査 · Linux TUIの複数ペインでの画像貼り付け

既存の単一ペインで使う `crates/tui/src/view.rs::ClipboardJob` は、X11またはWaylandから実画像を取得し、現在の管理WSに対応する `ClipboardTarget` を使って画像を送る。取消を受けると取得コマンドを回収してから戻る。端末に送るパスとCtrl+Vの代替は、既存の `Interactive::clipboard_input` で現在の入力モードとキュー容量に合わせられる。 [X11実機](../20261122-native-tui-clipboard-x11/test-result.md) [Wayland実機](../20261122-native-tui-clipboard-wayland/test-result.md)

サーバーの `crates/server/src/runtime/http/clipboard_image.rs::receive` はsession・管理WSのID・pane ID・run IDを照合する。保存と受理は既存の画像レーンが担当する。成功応答が既に作られた時点で表示を切り替えた場合、保存済み画像は既存の期限管理へ任せ、TUIはそのパスを旧・新どちらにも送らない。

`crates/tui/src/connection/tab.rs` は一つの管理WSの所有下で複数の表示を確定し、各runの描画後ACKを持つ。`view/tab.rs` は選択変更を一か所で適用し、到着済みのWSの配置変更を通常入力より先に処理する。この画面の先行処理へ画像完了の確認と取消を組み込む。現行Vueの `web/src/client.ts` もアクティブ・描画済み・現在のrunを選択する。 [通常入力の検証](../20261122-native-tui-tab-input/test-result.md)
