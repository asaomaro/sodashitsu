# native server startup review

## タスク点検ログ
- T1 R1 should: actual HTTP caller切断/停止とaccepted auth saveの結合試験を追加。実AuthStorage saveをprivate cfg(test) gateで停止、HTTP待機をabortしてshutdown、settlement前のlease/未停止、release後の保存session1/normal stop/current restartを確認。[conv:-]

- T1 R2 native_rpc_taskcheck: CHECK: ok / FINDINGS: 0。HTTP切断/停止/実AuthStorage gate/leaseと保存の結合を再点検。

- T2 R1 should: CLIの43文字alphabet検査をcanonical base64url32bytes+再encode一致へ修正。env/Set-Cookieの実CLI回帰、fix-only負対照/復元/正対照を追加。[conv:regression-negative-control]
- T2 root: manager JoinErrorを消費して二度目waitをClosedへ。専用unitとfix-only負対照（旧版panic）/復元/正対照を追加。[conv:regression-negative-control]

- T2 R2 native_rpc_taskcheck: CHECK: ok / FINDINGS: 0。canonical env/Set-Cookieとmanager error待機の修正差分を再点検。

## cross
- R1 should: production no-proxy試験がNO_PROXY/no_proxyを継承していたので空へ固定。proxy大小文字6変数を、試験がbindして保持する未listen loopback portへ固定。実proxyへ接触せず例外による偽成功を防ぐ。[conv:-]

- cross R2 native_rpc_taskcheck: CHECK: ok / FINDINGS: 0。隔離proxy条件と検出力/復元の修正差分を確認。

## ラウンド1（fresh final）
独立native_server_final: CHECK: ok / FINDINGS: 0。全27product file差分/現在要件/所有・認可・停止・資料と証跡を全5観点で点検、未解決指摘なし。rootはAC1–5/current直接結線と未検証境界を照合、coverage5/5 gap0。
