# 調査 · 操作WSからのローカルWebプレビューヘルパー

## R1 · 固定TypeScriptの起動経路と枠

`176b20258b2082fa92b70abebc07e08e3023caef` の `ManagedPreviewHelpers.ts:20–74` は（操作WS、表示先）で確認を一つにまとめ、表示のOriginを割当てなしに読み、照合値の同期削除と開始予約を同じ呼出しで行う。 `:76–147` は同じキーの起動を一つにまとめ、対象の機器、専用管理接続、ループバックを所有し、接続が終わる場合の回収を待つ。選択した機器まで含めて照合する。固定版が公開する枠は確認全体32・各WS2、ヘルパー全体32・各WS8。Rustでは途中の待受も既存のゲートウェイと同様に回収完了まで枠に含める。

`WsServerWs.ts:169–178` は同じPCへのショートカットを物理接続とHost/Origin、転送ヘッダーの不在で判断する。 `surface/methods/preview.ts:8–20` は操作WSの資格、同じPCか一次証明か、停止対象の所有者を別々に判定する。

## R2 · Rustの既存処理

- `runtime/transport.rs` の `SocketIo` はTLSの前のTcpStreamを所有する。実peer、実宛先とTLSの有無を表す内部extensionを公開TCP routerにだけ追加できる。bridgeは `transport::serve` を別のrouterで使うので、そのextensionは評価しない。
- `runtime/http.rs:72` はHostとOriginの単一性および設定済みの値をすでに検査する。 `http/preview_origin.rs::PreviewOrigin` は実公開Originと転送Originを表す。新しい実TCPの同一PC根拠はこのOriginと別の型にし、両方を通常WSの認証後に使う。
- `runtime/ws.rs::run` はプレビュー処理の結果を待ちながら受信を続ける。開始保留中の停止を実現するため、制御コマンドは読み取り・返信の既存分離を維持する。別接続の処理へ同じ生UUIDを直接渡さず、現行の `ConnectionGrant` と `CallerGrant` を維持する。
- `runtime/panes/preview.rs::ManagedViewer` と `panes::managed_preview_viewer` は現在のWS、run、Originの読み取りを提供する。 `ManagedViewer::ended` は元WSとrunを監視する。確認にも使う場合は、明示取消・期限の時点でも現在の許可を照合する必要がある。 `runtime/ws/preview/managed.rs::start` は資格を再検証し、Rustの共用helper::run、専用リース、回収待ちを再利用する。
- `preview-helper::probe::Probe` は待受の所有とjoin、消費と物理writeの遮断を実装済み。レジストリーから同期停止と照合をし、別タスクからjoinする場合だけ狭い共有能力を足す。

## R3 · 境界を比較する試験

現行TCPでCookie + soda.v1 + Originを使ったWS、同じTCPへForwarded付きのWS、同一ログインの別WSを個別に用意する。確認待受を発行した場合は別の実HTTPで公開識別子を取得し、規定のHostで得た証明だけをWSに提供する。ワイヤの型・認証、境界の等号、終了待ち中の枠を単独で確認する。その後、手動の既存実Chromium/OpenSSHも起動する。

### 確認待受の所有

証明ライブラリの受け入れは `c628ffbd`。同じUUIDを持つwatchでも、元の表示許可が取消された時点で以前の確認を失効させる。元管理WS・runの終了監視に加え、`viewers.rs::Viewers::apply` のUnwatchや期限による除去を同期的に閉じる寿命を管理する必要がある。既存の割当ての `RunSendGate` とdeadline更新を見本にして、待受・取得結果・開始を合わせる。IPv6リテラルの親はChromium CSPで対応できないため、証明が必要な場合は設定済みのホスト名を案内する。
