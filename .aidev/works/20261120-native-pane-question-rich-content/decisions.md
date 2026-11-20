# 決定記録

## D1 · 現行RustのフォームとTypeScript版の判定順を組み合わせる

条件は固定版の `askVisible`、`collectAsk`、`checkAskAnswer` とUIのfixtureを基準とする。一次情報は `research.md` に記録した。入力名 `show_if`、識別子、未知キー、回答の上限は現行Rustの規則に従う。条件内で文字列・配列を比較し、テーブルの辞書は一致しないとする。

## D2 · 質問を公開するサーバーが準備と容量を所有する

SSHを含め、実ペインとBrokerがあるサーバーでパス、URL、権限、寿命を照合する。媒体は待機中と公開中を合算して128MiBの共通枠とする。旧版の設定にあったループバック専用の緩和より小さい同じ既定値を全接続に適用する。通常利用時の常駐負荷と、上限による過負荷防止を重視した。

## D3 · 質問への操作を親画面で完結させる

固定版の成果物iframeと可視レイアウトに沿う。アプリの資格と確定操作は親画面が所有する。現行Rustの既存WS上限に合わせて媒体の分割サイズを512KiBとし、公開ソースからの読み取りと、現在のscopeを照合する送信を分ける。成果物は表示対象が変わるまで同じフレームへの1回の本文引き渡しで公開する。

## D4 · HTTPSのTCPとHTTP処理を同じfutureで所有する

宛先とリダイレクトの判断はTypeScriptの `RemoteImageFetcher` の順序を引き継ぐ。Rustでは既存のRustlsとHyperに承認済みTCPを渡し、HTTP接続と応答を同じfutureで進める。応答を処理中の取消で、ソケットの所有を解いてから容量を返せる。TLS名は元のURLを使い、OSのルート証明書をサーバーごとに遅延読込みする。URL解析とルート取得は既にロック済みの依存を使う。名前解決が実行中の場合は `OperationPool` がペイン枠を持ち、解決が戻ってから解放する。

IPv4の特別用途区分とIPv6のIETF割当、文書用の `3fff::/20` を公開先の判定に反映した。 [IANA IPv4 Special-Purpose Address Space](https://www.iana.org/assignments/iana-ipv4-special-registry) [IANA IPv6 Special-Purpose Address Space](https://www.iana.org/assignments/iana-ipv6-special-registry)

## D5 · HTML文書の再描画で元のポートを照合する

Chromiumでは `document.write` の完了で二回目のiframe loadが起きる。この時点で送った照合値が元のポートから返ることを確認する。元の文書が直ちに消え、終了通知を取得できない場合は枠を閉じる。本文は最初のポートに一回だけ引き渡す。成果物の表示先は親CSPの `frame-src` で制限し、HTML枠でのWebRTC生成は本文実行前に停止する。
