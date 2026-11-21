# タスク · ブラウザーPCのプレビューゲートウェイ

認可、転送、手動起動の各境界をローカルコミットで確定し、最後に通常経路からまとめて観測する。既存の制御WSとアプリ輸送の型を使う。個別の待受はローカルでしか使えないため、一つのworkで結線する。

- [x] T1 · ループバック待受と期限付き認可を実装する。
      対象: `crates/sodactl/src/web_preview/gateway.rs` と認可モジュール（新規） / 固定版 `LoopbackGateway::listen/admit/handle/close`
      依存: なし
      AC: AC1, AC2, AC3
      実TCPによるHost・Origin・予約経路・Cookie・並行認可・認可本文境界を確認する。期限を制御し、本文が途中の接続と、チケット消費確定からCookieの物理送出までの間に閉鎖した接続を別々に回収する。後者でCookieが届かず旧チケットを再利用できず、別リスナーで認可できることを確認する。接続の許可枠をアップグレード後も実ソケットの終了まで保持する。認可と寿命を独立点検する。
- [x] T2 · HTTPとアプリWSを同じ制御接続へ転送する。
      対象: `crates/sodactl/src/ws_client.rs::Socket::call`、ゲートウェイの転送・待ち行列（新規）、`crates/protocol/src/web_preview/{http,app_socket}.rs` / 固定版 `RpcPreviewTransport.ts`
      依存: T1
      AC: AC2, AC4, AC5
      HTTP入力・応答を独立に進め、ヘッダーとCookieの境界、上限、120秒とSSEを確認する。物理アップグレード前に上流で選択したサブプロトコルを照合する。共有64回/秒、有界キューと制御優先、結果不明の書込み、開始を待つブラウザーが消えた後の取消を独立点検する。実際のRPC記録で、HTTPとWSの読取り・書込みが共有枠を消費し、更新・取得・取消が進み、既知の `capacity` は次の窓で最大1回だけ再試行され、書込み結果が不明な場合の再送がないことを照合する。
- [x] T3 · 通常の手動ヘルパーの入口と案件単位の寿命に結線する。
      対象: `crates/sodactl/src/web_preview/helper.rs`、`crates/protocol/src/web_preview/preparations.rs` の `preview_helper_active`、`runtime/panes/preview/preparations` と通常/B制御経路 / 固定版 `PreviewService::work`
      依存: T1, T2
      AC: AC1, AC3, AC4, AC5
      実待受を仕事に登録し、同じ制御接続でリース、仕事、現行案件を扱う。現行役割と候補世代を実送出でも検査し、誤った役割・旧表示を排除する。表示撤回・管理接続の終了・期限の各閉鎖を独立点検する。無通信と混雑の両方で、表示撤回の成立から11秒以内に欠落か管理接続の喪失を検知し、対象リスナーと上流だけが閉じ、別案件は続くことを確認する。接続の出力と失敗に認証値を含めない。
- [ ] T4 · 隔離した配布ビルドをChromium、実PTY、実OpenSSHで観測する。
      対象: `scripts/smoke --preview-gateway` の新規フィクスチャ、既存 `scripts/smoke_web_preview_{http,app_ws}.py`
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC4, AC5
      通常CLIで起動したA/Bの仕事を使う。管理WSで起動情報を受け、Chromiumでフラグメント消去・認可・最初のアプリ応答を確認してから、管理WSで受理を返す。POSTは `/echo?fixture=1` の `native preview`、SSEは終端前の `data: first`、WSは `preview 日本語` と `00 FF 01` を照合する。上流で `Cookie: session=fixture`・`X-Preview-Test: fixture` とゲートウェイCookieの未着を、Chromiumで応答CookieのDomain除去・予約Cookieの除外・`X-Preview-Response: fixture` を確認する。B表示の撤回と別Bの物理SSH切断を実施し、対象上流の閉鎖と同一Aストリーム、ペイン・run・端末WSの前後の別出力を照合する。拒否から上流へ着かなかったことも観測し、横断点検に含める。
