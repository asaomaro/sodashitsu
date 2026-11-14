# レビューガイド: 拡張process transport

## 変更概要 / 目的

Node/native childと通信できるopt-inのLinux transport。設定済み拡張の承認/scope/自動起動を担うcontrollerは未実装。

## 重要ポイント

- process/mod.rs: stdin512行/8MiB、packet保持中もbyte permitを維持。CompletionはProcess drop後も観測可能。
- process/io.rs: read/byte permit/send/writeの各待機からキャンセルできる。receiver閉鎖も空き待ちへ届ける。
- process/linux.rs: setsid、SIGCHLDとWNOWAIT、group signal後のreap。Drop guardはChildより先に動く。
- tests/process.rs: 実Node/native、子孫/SIGTERM無視/drop/runtime終了/EOF/未消費出力/held packetsを確認。
- negative-*.txt: 旧処理で実失敗を確認した回帰ケース。テスト期待値を都合よく変えていない。

## リスク / 確認したい点

cleanupはgroupへの2秒graceを常に適用。正式なlatency/CPU/RAM比較は未実施。
Windows/macOS、承認/環境フィルタ/Node resolver/rate/coalesce/restartは後続。
実利用環境の切替は未実施。意図的なgroup離脱や孤立zombieのinitによるreapまでを保証するsandboxではない。
