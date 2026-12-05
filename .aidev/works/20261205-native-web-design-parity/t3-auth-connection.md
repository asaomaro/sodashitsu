# T3 追加ログイン手段の接続

採用 Vue の `LoginView` と設定の「追加ログイン手段」を Rust の通常ブラウザ認証へ結ぶ。現行トークンに加え、使い切りコードまたは認証アプリのコードでブラウザセッションを開始できるようにする。

## 一次ソースとの対応

固定 TypeScript HEAD `176b20258b2082fa92b70abebc07e08e3023caef` の `docs/otp-login.md`、`packages/server/src/auth/OtpAuth.ts` と `LoginRateLimiter.ts`、`packages/server/src/http/HttpServer.ts::{handleLogin,handleLoginSettings}`、`packages/client-core/src/net/Connection.ts::login`、`packages/web/src/components/{LoginView,LoginSettings,SettingsDialog}.vue` を照合した。

| 操作 | 採用する動作 |
|---|---|
| 使い切りコード | 先頭のゼロを含む ASCII 数字12桁、5分、1回。発行はサーバ全体で最新1件。再発行・失効・再起動・トークンリセットで使用不可。ハッシュのみメモリに保持する。 |
| 認証アプリ | 20バイトの乱数を Base32 無パディングで表示。TOTP は HMAC-SHA-1、6桁、30秒。現在・前・次の順に、機器の最後の受理カウンターより大きいステップだけを照合する。登録確認のカウンターから再使用を拒否し、再起動後にも維持する。 |
| 認証アプリの登録 | 登録名は空白のみを拒み、最大64 UTF-16単位に収め、保存前に trim。通常セッションごとに保留1件、全体16件、5分、確認試行5回。確定済みは8件まで。開始時に限り手動キーと `otpauth` URI を返す。一覧は UUID、名前、登録時刻。削除後はその登録での新規ログインを拒否する。 |
| 試行制限 | `DefaultLoginRateLimiter` は `req.socket.remoteAddress` ごとに全方式共通の失敗1分5回・1時間20回を記録する。`OtpAuth::verify` は成功も含めて追加方式の検証を全体1分20回に抑える。現行 Rust `Clients::login_allowed` の全体8試行/秒は受け口の負荷上限として再利用する。接続元別の制限は原典の利用契約であり、採用 `LoginView` の待ち時間説明にも出る。 |

## Rust の受理・保存・失効

- 通常トークンは `auth::Secret` と `Command::Login` を継続。`auth/` の既存有界キューに、追加方式でのログインと通常セッション所有の設定操作を追加する。コードを `Secret` の43文字形式に変換しない。`AuthService::submit` 受理後は `Worker` が処理と保存を所有する。`Operation::wait` の取消や HTTP の期限切れを仕事の取消に使わない。処理待ちを失ったクライアントは一覧を取得し直せる。発行・確定・ログインを自動再送しない。
- 管理要求は `verify_normal_session` の条件を再利用し、現在の通常 Cookie とトークン世代 UUID を Rust 側で固定する。`session()` は actor も返すので、設定は actor を排除してから通常 Cookie を得る。bridge と local-terminal lease は拒否する。本文受領後、ワーカー操作時、保存完了後の結果公開時に owner と世代を照合する。`with_current_session_owner` は bridge 等も受けるのでそのまま使用しない。通常セッション判定の共有部分を利用し、秘密と世代を照合する同じ同期区間で成功応答を確定する。保留登録は owner の verifier に保持し、logout・期限で使えなくする。UI の取消は現行版にもある cancel action を呼び、同じ owner の保留を破棄する。
- 世代の compare-and-set と単一 worker を使う。TOTP 登録・削除・カウンターに別の永続ストアを作らない。現行 `AuthData` の active credential record に `totp_devices` を通常の任意フィールドとして追加し、フィールドがない現行 Rust 保存で空一覧から開始する。秘密は20バイト固定、カウンターは非負整数、IDは非nilかつ重複を拒み、型・件数・ファイル上限を既存の `AuthData::parse` で確認する。`StateFiles` の私有 `auth.json`・状態ディレクトリ lease・直列IO・atomic replaceを使う。`StateFiles::save` に汎用ファイルCASはなく、所有する auth worker とトークン世代の照合が競合制御点。Node `otp-auth.json` を読まない。
- `Worker::issue` の通常セッション生成、件数・衝突検査、保存後の公開を通常トークン・追加方式で共有する。内部 `IssueSession` の `expected_version` 契約も維持する。OTP は有効コードの受理時にメモリから消費する。新規セッション行と、TOTP の場合は使用済みカウンターを同一の `AuthData` 候補へ加える。`AuthStorage` の確定結果を待ち、世代を再照合してから新規 session の memo/live と `Set-Cookie` を公開する。保存中は auth state のロックを持たず、既存セッションの `last_seen` を巻き戻さない。永続化エラーでは候補を公開せず、認証を fail closed にして再起動時の実保存読取りか既存の成功したリセットで確定し直す。runtime では `StateFiles::work` の fault 経路を再利用する。
- `ResetToken` 受理時の `rotations`、通常セッションの解除と `Revocations` を再利用する。worker 内の同じ token reset で新しい credential record を空の登録から作り、発行済みOTP・保留を破棄する。保存中の旧世代の login/settings には Cookie やキーを公開しない。追加ログインで得た通常セッションも通常の logout/reset/WS 失効に参加する。登録削除は以後の認証を止める操作として原典どおり扱う。
- 暗号は既存の依存を直接指定して利用する。`Environment::bytes` の OS 乱数から偏りのない12桁を得る。OTP の SHA-256 verifier と検証時の `subtle` 定数時間比較を `auth/crypto` の方針に揃える。TOTPの HMAC は lock 済み `ring` 0.17.14、Base32 は `data-encoding` 2.11.1。URI のラベルと query は runtime の `url` を使用。秘密やコードを `Debug`、状態配信、エラーに含めない。

## API・Vue・検証

- `runtime/http.rs` の `POST /api/v1/login` は現行の `{token}` と `200 {authenticated:true}` を維持し、`{token,method:"otp"|"totp"}` を選択入力として追加する。`/api/v1/login-settings` に GET と JSON POST `issue/revoke/begin/cancel/confirm/remove` を置く。既存 `valid_origin`、本文サイズ・時間制限、`no-store`、エラー正規化を使う。両入口は通常 HTTP/TLS 専用。失効したセッションとログイン時の不正コードは401、Origin/Host拒否は403、登録確認コードを含む不正な設定要求は400。
- `transport.rs` で HTTP/TLS の受理時に確定した TCP IP を全OS共通の小さな request extension で渡す。Linux 専用のプレビュー `AcceptedPeer` と同じ受理位置から得る。試行制限はこの IP をキーにし、IPv4-mapped IPv6 は正規化する。単調時計の有界窓を用い、同一元からの並行要求が失敗枠を超えて検証されないよう順序を固定する。Rust middleware の429は `Retry-After: 1` を一律に挿入するので、試行窓を付けた429では適切な残り時間を保持する。内部エラーはコード不正の失敗枠へ加算しない。
- `web/src/client.ts::authenticate` と `web/candidate/native-connection.ts::login` で方式を引き継ぎ、現行の501を除く。401→`bad_token`、403→`origin_rejected`、429→`rate_limited` と正規化した待ち時間、実HTTPのその他の失敗→`http_error`、応答のない通信失敗→`network_error`。現行 `Client.http` は共通 `httpError` で status/headers を落とすため、認証でその情報を渡す小さな変更を行う。認証成功後の `connect()` は採用 Vue が持つ。`SettingsDialog.vue` の未対応文言を既存 `LoginSettings.vue` に戻し、バージョン付き設定 API・同オリジン・無キャッシュで結線する。既存の `qrcode` によるブラウザ内 SVG と手動キー欄を使う。
- 主な変更候補は `crates/server/src/auth/{data,model,state,worker,crypto}.rs` と追加方式の小モジュール、`crates/server/src/runtime/{http,transport,lifecycle}.rs` と設定 handler、`crates/server/Cargo.toml`/`Cargo.lock`、上記の Vue と Client。`AuthStorage` の保存口と `runtime/storage.rs` の既存経路を使う。`Token` の直接構築は auth worker と `auth/state/bridge/tests.rs` の fixture に各1箇所。既存 JSON fixture は追加フィールドの省略時の読み込み確認に使える。
- `auth_lifecycle` の `Gate`／`fail_save` と runtime の既存 fixture を使う。HMAC-SHA-1 TOTP の標準ベクター、期限境界、同じコードの並行受理1件、登録owner・上限・取消、再起動後の replay 拒否、削除、リセットと保存の競合、応答待ち取消後の保存完了、発行の保存失敗時に memo/live が有効化されないことを検証する。実HTTPでは両方式の通常Cookieと、通常Cookie/別owner/bridge/local-terminal・Origin/Host・試行制限・`no-store` を確認する。隔離ブラウザで採用設定から発行／登録→別コンテキストの LoginView→実WSの利用、期限切れ／再使用と表示、QRの外部送信がないことを確認する。

実装開始前に確定するのは、20回の全体窓を原典コードと同じ汎用401へ合流させるか、理由が分かる429で通知するか。どちらでも検証を20回で止め、クライアントが401と429を既存UIで区別できるようにする。
