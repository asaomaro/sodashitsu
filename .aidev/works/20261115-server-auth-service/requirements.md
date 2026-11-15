# 要件: Rustサーバー認証サービス

## 背景 / 課題
利用者のRust全移行を継続し、親T6のdomain/auth/read-only serverへ進む。session domain文書境界は着地したが、Rustには認証サービスが無い。charterなし。既存AuthService/AuthFileの保存内容と失効条件を保つ必要がある。

## 目的 / ゴール
Nodeで発行した資格情報をRustでも検証でき、token生成/更新、session発行/確認/延長/失効、Cookieの扱いを後続HTTP/WSへ組み込める状態にする。

## ユーザーストーリー
- US1: 利用者として移行後も既存のログインを使いたい。tokenやsessionを作り直さず接続を継続したいから。（AC1, AC2）
- US2: 利用者としてログアウト・token更新で確実に接続を失効させたい。並行ログインや保存遅延で失効をすり抜けたくないから。（AC2, AC3）
- US3: 利用者として軽量な常駐基盤を使いたい。認証計算/保存待ちで無制限に処理やメモリを増やしたくないから。（AC3, AC4）

## スコープ
### 対象
Rust server crate内のAuthService相当とauth.jsonデータ境界、初期化/token/session/有効期限/保存直列化/失効通知/Cookie処理、注入storageと実cryptoを使う比較・障害/並行試験、release入口。
### 対象外
HTTP/WS listen、Origin/OTP/ローカル秘密照合、実state-dir I/O、TLS/ネットワークproxy。注入storageを通して後続persist/serverへ結線する。親T6全体は今回で閉じない。

## 機能要件
- F1: frozen AuthService/AuthFileをrootで確認し、旧salt/hash/token/sessionID形式とNodeのcryptoパラメータ・保存shapeを維持する。secretや入力をエラー/Debug/logへ漏らさない。
- F2: token初回生成/再利用、正誤login、session発行、14日TTL/最終利用延長、5分の永続化間引き、起動/発行時prune、未知logoutの保存抑止、named Cookie/percent decode/属性を維持する。
- F3: token更新中/更新前versionを持つ遅延login/発行を拒否し、失効を通知する。保存を直列化し、保存失敗/取消/遅延で資格情報の古い版を再承認せず、メモリ更新と永続化完了の区別を明示する。
- F4: 暗号処理/入力/保存待ち/通知の保留を有界にし、verifySessionにディスクI/Oやscrypt計算を入れない。CSPRNGと定時間のhash比較を使い、独自暗号を作らない。

## 非機能要件 / 制約
Node拡張/Vue/Python据置、元repo/frozen/稼働server/実state/実資格情報は不変更。fixturesは明示dummy。原典/crypto資料照合はroot。full/autonomous、重要taskcheck/cross/fresh最終review、task別local commit、全体完了まで途中push無し。

## 完了条件 (受け入れ基準)
- [ ] AC1: rootがAuthService/AuthFile/関連testsとNode/Rust cryptoの一次情報を確認し、source hash付きのdummy比較データを採取。token/hash/session/Cookie/期限/保存shapeの相互互換を検証する。
- [ ] AC2: Rustの初期化/生成/ログイン/発行/確認/延長/prune/logout/reset/Cookieが比較caseを満たし、Node生成hashをRust検証、Rust生成hashをNode検証できる。既存ISO保存時刻と再起動セッションを維持し、特殊な時刻/JSON境界の対応差は明示する。
- [ ] AC3: rotation競合/遅延保存/失敗/呼出取消/期限境界を検証し、失効通知・保存順・失効後の拒否を確認。有界crypto/入出力/保留と秘密非漏洩を試験する。
- [ ] AC4: doccheck/重要taskcheck/cross/workspace checks/committed外部release smoke/fresh最終reviewと修正再reviewを通してlocal着地し、親T6を未完了のまま次のserver実装へ継続する。

## 未確定事項 / 調査
暗号crateとNode既定パラメータ、auth timestampの互換範囲、storageと資格情報version/rotationの順、取消に対して生存する保存・発行意図、cookie Unicode/percent/trim、予算と実source例外をresearchで確定する。
