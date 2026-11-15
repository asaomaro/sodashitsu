# 要件: native HTTPS/WSSとLAN接続

## 背景 / 課題
native親T4の最初のsliceがd86b5f1で着地。Linux loopbackのsoda/CLI/HTTP/WS/current保存・認証・停止は実起動済みだが、LAN/TLSは未実装なので非loopbackを拒否している。次に安全な実LAN transportへ接続し、親T4のread-only server起動を完成させる。charterなし。

## 目的 / ゴール
新規利用者が明示した証明書/keyと公開名でRust serverをHTTPS/WSS起動し、正しく検証したTLS接続からCLI/HTTP/WSで認証・状態読取りを行い、現在の失効/保存/有限資源/停止所有を保てる状態。旧Node設定・資格情報・初回切替処理に依存しない。

## ユーザーストーリー
- US1: LAN上の利用者としてHTTPS/WSSで認証と状態読取りを行いたい。資格情報を暗号化し、意図した接続先を検証できるから。（AC1,AC2,AC3）
- US2: 管理者として証明書/key/公開名を明示した設定で起動・通常再起動したい。不正設定で公開や資格情報生成を成功扱いしたくないから。（AC1,AC2,AC4）
- US3: 利用者としてTLS化後も接続/保存/失効と停止の所有を失いたくない。handshakeや切断が通常の資源制限を迂回しないため。（AC3,AC4,AC5）

## 対象
Linux native runtimeにHTTPS/WSS、明示certificate chain/private key/公開名とHost-Origin検査、Secure session cookie、TLS-aware ready URL、CLIの検証済HTTPS/明示CA trustを追加。TLSなしloopbackは通常機能として維持し、非loopback plaintextは拒否。現在のauth/domain/HTTP/WS/CLIへ直接接続し、別APIやcompat adapterを作らない。

## 境界 / 対象外
自動cert発行/ACME・既存Node設定探索/旧token移送・不正保存の救済・insecure TLS検証無効化は実装しない。証明書/keyは利用者が明示した現在の通常TLS素材として読む。試験は独立したCA/cert/key/temp state/portのみ、実machineの証明書・資格情報・稼働serverは使わない。PTY/mutation/再接続は親T5、VueはT6、他service/OS/正式性能は親後続。

## 機能 / 制約
- F1: sodaの明示設定からTLSを準備し、HTTPS/WSSで実起動する。証明書/key不正・組合せ不一致・公開名不備は拒否し、TLS失敗をplaintextへ落とさない。成功時のready URLは接続可能な公開名/scheme/実portで、不特定bind addressを公開URLとして偽装しない。
- F2: Host/Originは実bind IPと公開名を区別して有限な許可集合で検査。TLSのCookieにSecureを付け、plaintext loopbackと文脈を混同しない。HTTP/WSとも既存のcanonical session、権限/失効/入力上限を維持する。
- F3: CLIはHTTPSで証明書chain/hostname/期限等を通常検証し、必要な独立CAを明示指定できる。検証失敗を成功やHTTPへfallbackせず、secretをquery/argv/logへ出さない。proxy/redirect/retry無効化、応答予算/期限を維持する。
- F4: certificate/key読取りは有限・同file/型/permissionを検証し、private key内容をエラーへ含めない。新依存は一次source/license/MSRV/featureを確認し必要機能だけで構成。PEM等の通常標準を旧applicationのreaderと混同しない。
- F5: handshakeにも接続枠/並列/時間上限を置き、idle/stalled/rejected handshakeがFD/枠を残さない。accept→TLS→HTTP→WS→失効/停止/dropの所有を保ち、accepted auth/IO/leaseとshutdown settlementを壊さない。
- F6: current native保存/UUID/auth generation/APIは維持。current Configのproducer/consumerを同時に直接更新し、旧Config reader/defaultで救済しない。各task local commit、途中pushなし、重要taskcheck/cross/fresh final/committed外部smoke。root実装/一次source照合、ユーザー判断不要なら次PTY/Vueまで自律継続。

## 完了条件
- [x] AC1: release soda/currentCLIで隔離HTTPS/WSSが起動し、明示公開名/実port/ready/通常再起動とplain loopbackの両方を確認。非TLS LANは拒否。
- [x] AC2: certificate/key/public name/Host-Origin/Secure cookieの正負、不正TLS素材非漏洩・非fallback、既存current保存/UUID非上書きを確認。
- [x] AC3: CLIのCA/hostname/chain検証、認証済みHTTP/WS/失効を実transportで確認。wrong CA/hostname/insecure設定を成功にしない。
- [x] AC4: finite handshake/FD/接続枠とcold/drop/cancel/shutdown/accepted保存所有を検証し、不明な結果を成功にしない。
- [x] AC5: allconsumer/static/必要な回帰負対照/production外部smoke/独立review/local task着地とdocsを揃え、親T4を評価して次T5へ継続。正式他OS/性能・製品全体は未完了として残す。

## 調査へ送る事項
現行Rust TLS/PEM/client trust依存の公式API/feature/ライセンス/MSRVと既存runtime IO/Config/Host-Origin/CLI producer、有限handshakeの所有をrootが一次資料とactual sourceで確認する。新TLS state/transport境界を跨ぐためresearch/architectureを実施。概ね数十file以内の独立sliceへ分解する。
