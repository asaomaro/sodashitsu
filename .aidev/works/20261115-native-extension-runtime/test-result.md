# 検証記録: 拡張サーバランタイム

## coding T1
- empty登録/現在snapshot、取消後future完走、owner abortのIO/lease所有、10秒shutdown期限後の回収、extension失敗時auth停止を検証。30 lib tests成功後にauth失敗observer試験を加え、当該caseも成功。最終全数は後続で集約する。
- 初回試験resolverの戻り型compile errorはt1-first-compile.txtに保存し、実traitのPrepareErrorへ訂正。T1時点の管理API未接続dead_code warningはT2の接続で解消する。
- negative-t1.pyは本体の当該修正だけを戻し、cargo testで再buildして実行、finallyで元bytes/SHAを確認して復元、再build後の正対照を実行する。abort-lease、accepted-future、auth-cleanupの全3caseで負対照失敗・正対照成功。
- auth-cleanup初版負対照は通ったため採用せず、observerを保持してHealth::Stoppedを直接検証するcaseへ強化（D5）。初版成功ログもauth-cleanup-negative-initial-passed.txtへ保存。これは回帰識別に不十分だった試験の証跡。

## 失敗の証跡
原出力は本workの*-negative.txt / t1-first-compile.txtを無加工保存。test工程開始後も本節と原ファイルを維持する。

## 起動確認（smoke）
committed外部worktreeでtest工程時に実施予定。

## 未検証の穴
現時点T2/T3未実装。正式性能・3OS・設定/承認UI・配布・業務サービスはこのleafの完了を意味しない。

## coding T2
- 現在のHTTP一覧/log/reload/restartを接続。実HTTP認証・ログアウト後拒否・Host/Origin/query・空body/8KiB・JSON/unknown/duplicate fields・key限界・不正current登録の診断と原bytes保全、修正後の問題解消を1統合caseで検証成功（t2-http.txt）。
- 初回はassert_eqの診断文字列のcompile errorを訂正。原ログt2-http-first-compile.txtに保存。
- 実controllerのblocking launchを保留し8件受付を満たす→9件目Busy→受付済みの1資格情報をLogout→解除後dequeueでUnauthorized、他7件は成功。2秒cleanup/reap含め成功（t2-queue.txt）。
- T1の一時dead_code warningsはHTTP接続で解消。

## coding T3
- 明示test-support/envでRust/nativeとNodeの実peerを用いた4統合caseが成功。hello/features/panes/unsupported、実URL/cwd/HOME、pane追加/削除、HTTP切断後restart完了と非対象run不変、current登録追加/変更/削除、旧PID回収、server再起動、200行log上限とspawn失敗の分離、project pending/承認/root scope/承認失効時reapを検証。
- 初版の括弧compile error、state envelope誤認によるtimeout、設計通りBusyに遭遇したHTTP正常系の失敗は原ログを保存。製品契約を変えず試験を訂正（D6–D8）。
- clippy初版は新試験helperのcollapsible_ifを指摘。原ログを保存し、同じ条件をlet-chainへ整形。最終結果を以下へ追加する。

## 最終root検証（coding完了時）
- `SODA_TEST_EXTENSION_BIN=... cargo test -p sodashitsu-server --features test-support`: **90 passed / 0 failed / 0 skipped**。32 lib +17 auth lifecycle+6 auth values+1 binary args+4 extension HTTP/real peers+6 panes+7 runtime+9 terminal stream+4 TLS+4 topology。raw `final-server-90.txt`。同一caseの途中実行を加算しない。
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: pass、raw final-clippy.txt。
- `cargo fmt -- --check` / `git diff --check`: pass。
- Vue sourceは変更していない。既存27browserは外部committed worktreeのsmokeで実行し、rootでは二重実行しない。

## cross修正の回帰検証
- D9: 設定だけを変更してlogを50回pollしてもrunが不変、明示reload後だけ置換する実Rust peer caseを追加。Logでpublishする条件へ戻して実buildすると失敗、元bytes/SHAを厳密復元して再build後成功（log-observation-negative/positive.txt）。
- D10: 非UTF8 OS state path下の不正current登録も診断JSONを返し、原設定を保つ。PathBuf直接serializeへ戻して実buildするとpanic/失敗、元bytes/SHAを厳密復元して再build後成功（non-utf8-diagnostic-negative/positive.txt）。
- negative-t3.pyに再現手順を保存。試験中は他のbuild/edit/reviewerを動かさず直列実施。修正後の6 extension統合case成功。製品を変更したため最終server全体/静的検証を再実行する。

## cross修正後の最終root検証
- `cargo test -p sodashitsu-server --features test-support`（明示native fixture/env）: **92 passed / 0 failed / 0 skipped**、raw final-server-92.txt。前の90case＋Log副作用と非UTF8診断の2case。前の実行を重複加算しない。
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` / `cargo fmt -- --check` / `git diff --check`: pass（raw final-clippy-r3.txt）。この後は製品変更がなければroot全体を二重実行しない。
