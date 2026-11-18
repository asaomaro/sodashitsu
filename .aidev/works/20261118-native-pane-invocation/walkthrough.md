# ペイン内から現在の実行を確認する

Linux の端末で `sodactl pane status --current` を実行すると、起動したペインと実行の ID が一行の JSON で返る。端末への接続は、サーバーが起動時に作る Linux のローカルソケットを使う。

- [サーバーの受付](../../../crates/server/src/runtime/pane_invocation.rs) はカーネルが返す UID と一本の期限を確認する。
- [ペインの所有](../../../crates/server/src/runtime/panes/hub.rs) は要求を現在のペイン・実行・個別の認証材に結び付ける。ソケット枠と処理枠を別々に保持するため、接続が先に終わった照会も枠を占めたまま回収される。
- [CLI](../../../crates/sodactl/src/pane_invocation.rs) は相手の UID と応答のペイン・実行を確認する。[利用方法](../../../docs/server-runtime.md#ペインの内側から現在の実行を確認する) に終了コードと同じ OS ユーザーに対する制約を記載した。
- [実起動の試験](../../../scripts/smoke_pane_invocation.py) は実ペイン A と B を起動し、A の CLI から B を指定する拒否と、ソケットが満杯の間の B の処理を観測する。
