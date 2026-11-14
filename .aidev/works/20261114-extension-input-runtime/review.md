# レビュー記録

## タスク点検ログ
T1: /root/request_raw_taskcheck、CHECK: ok、FINDINGS: 0。UTF8/UTF16/有界ログを独立点検。45trace全stepと追加bounds/error testsの計3tests、clippy pass。

T2: /root/request_raw_taskcheck、CHECK: ok、FINDINGS: 0。共有epoch/課金/line枠/yield/取消/permitを点検。6paused testsとclippy合格。

- [should][conv:-] examples/input_smoke.rs:53 ready受信までにproducerがqueueへ送信済みだと計時が遅れ誤失敗する（cross1）。対応: 計測前に送信を開始させないhandshakeへ修正し、consumerを意図的に遅らせる回帰確認を追加。

cross2: /root/request_raw_taskcheck、CHECK: ok、FINDINGS: 0。開始handshakeとdelayed consumer回帰確認、rate待機中の実flood停止/回収を再点検。修正前失敗→byte復元→passの証跡はnegative-smoke-delay.txt。
