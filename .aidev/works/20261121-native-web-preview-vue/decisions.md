# 判断 · Vueの手動Webプレビュー

管理画面はiframeの別オリジンの状態コードを読めない。Chromiumで、Resource TimingにTiming-Allow-Originを付けても200と502のステータスが同じ0になることを観測した。アプリのHTMLへのスクリプト追加や再取得に頼らず、完全一致する管理画面とブートストラップの信号と、現在のURLを変えずに送れる同一Originの予約Refererを用いる。根拠は[調査](research.md)。

空のHTTP 200で上流が `frame-ancestors 'none'` を指定すると、Chromiumは応答を拒否してもiframeのloadを通知する場合がある。書出しを完了の候補にする前に、最終応答の強制CSPが管理親Originを許すことと、Content-Dispositionがインラインであることを確認する。上流のCSP、本文、ダウンロード指定はブラウザーへそのまま渡す。同一の管理ページは外部からの埋込みを拒否するため、照合する親は認可済みの管理Origin一件。 [CSP Level 3](https://www.w3.org/TR/CSP3/#directive-frame-ancestors) [RFC 6266](https://www.rfc-editor.org/rfc/rfc6266.html#section-4.2)
