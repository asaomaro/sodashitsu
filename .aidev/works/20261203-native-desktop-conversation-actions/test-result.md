# テスト記録: 専用会話操作

## T1 基盤段階の検証（タスク全体は未完了）

rootがsource author STOP後にcargo fmtを実行し、1766ソース入力をSHA/mode固定。domain/protocolの通常release/lockedテストを実行して前後一致を確認した。実装のWS/起動/送信/停止結線はこの時点で未実装であり、これをT1全体または製品経路の受入に数えない。

- コマンド: `cargo test --release --locked -p sodashitsu-domain -p sodashitsu-protocol --features sodashitsu-protocol/json`
- 結果: 315件pass（doc compile-fail2件を含む）、failed0。50.685秒。
- [生ログ](evidence/t1-foundation-domain-protocol-v1.log)、[終了コードとlogSHA](evidence/t1-foundation-domain-protocol-v1.json)。
- freeze SHA `1d7d0c4a4cd8f1f057c1b9126337346c562a7ca8c24654af44d75b0c88f6ca65`。修正された既存バグの負対照ではなく、新規基盤と関連既存テストである。
