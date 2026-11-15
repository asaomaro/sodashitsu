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
