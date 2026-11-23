# 調査 · 現在のワークスペース構成を返す二つの操作

## A1 · 固定Node版

固定 `176b2025` の `packages/server/src/surface/methods/client.ts::client.hello` はクライアントの種別を設定し、`SessionService.snapshot` を返す。 `SessionModel.buildSnapshot` はworkspaces、tabs、panes、focusを返し、PTYの画面を転送しない。既存の比較アダプター `tools/perf/node_reference_layout.mjs` でこの公開操作と通常ログインを使っている。計測の接続では種別を初回に固定し、測定中は同じ値で呼ぶ。

## A2 · Rust版

`crates/server/src/runtime/ws.rs::Method::StateRead` は通常認証した同じ管理WSに現在のSessionDocumentを返す。 `crates/domain/src/model.rs` はworkspacesとそのtabs/panes、layoutとfocusを定義する。Nodeとは入れ子とキー名が異なる。WS認証と現在のメソッドはそれぞれ既存の製品を使う。端末画面のBEGIN/ROWS/COMMITは別の操作。

## A3 · 同じ採取点

`tools/perf/linux_tab_idle.py` と `tools/perf/linux_node_idle.py` の両版の実PTYとTUI、2本の直接接続に、採取器からの直接WSを一つだけ加える。同じPythonのフレーム読み書きを使い、送信から相関IDの返信全体が届くまでを単調時計で取る。PythonのJSON解析で応答IDを確認するが、状態の整合検査は計測区間の外。初回の登録・ログインも計測前に済ませる。Rustの既定は1接続あたり管理メソッド20件/秒なので、80ms以上間隔を設ける。根拠は `docs/server-runtime.md` の管理接続上限。
