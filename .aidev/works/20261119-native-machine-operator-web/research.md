# 調査 — Vueの接続先担当依頼

## 現在使える経路

- `web/src/App.vue::startMonitor` は遠隔ワークスペースの表示中に、操作元の通常WebSocketを1本保つ。 `Client::start` の通常のwelcomeで接続IDが確定し、接続喪失時は `Client::clear` が画面世代を更新する。新たにソケットを増やす理由はない。
- 現在の `MachineTransport` はB向けHTTPとWebSocketの物理接続を明示し、再接続で同一realmだけを置き換える。承認先はAなので通常 `monitor` のHTTPを使う。 `MachineTransport` ですでに許可されているBへのRESTは追加しない。
- `crates/server/src/runtime/http/work/machine_operator.rs` の一覧は64 KiB・1ページ4件。 `extension_operator::page` はIDの昇順、カーソルは続きがある場合だけ最後のID。 `kind` は `claude` と `codex`、一覧の状態は `pending` と `rejected`。本文と引受値の欄は持たない。
- `sodashitsu_tasks::machine_launch` の受付・照会は各4 KiB。通常のAのCookieと同じWebSocketが必要。 `location` は確定成功だけ、失敗理由は定数から返す。新しい画面や物理接続へ送信を移さない。
- `web/src/App.vue::confirmProtection` と `retainProtection` は、既存の作業中の文書と保留操作を移動時に保護する。現在のローカル復帰は初期ペインの明示宛先を扱っていないので、成功時のペインをこの経路に渡す。

## 検証の入口

`web/tests/machine-workspace.spec.ts` と `scripts/machine_web_fixture.py` は実Chromium、A/Bの実サーバー、OpenSSHと現在のWebSocketを使う。同じ隔離の起動条件で、SDKの依頼作成から承認とAのペイン表示を検証できる。一時的な応答喪失はブラウザー側の要求・通信を制御し、実際の接続で送った承認回数と描画で判定する。
