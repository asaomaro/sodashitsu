# テスト結果 — Webグラフからのペイン追加

## coding中の限定確認

base main `d8ca296a`。rootが実UID・私有HOME/tmp/XDGと既存release targetで実行。immutable log/JSONは `.git/aidev-notification-fixtures/local-work-inspection-primary/web-graph-pane-*`。

- `web-graph-pane-t1-protocol-v1`: exit0、11.632秒。`cargo test --release --locked -p sodashitsu-protocol --features json --lib graph_pane::tests` は8件PASS、failed0、ignored0。必須nullable/closed shape、要求の種類と名前の相関、2軸settled、NameConflict、8KiB境界を確認。

protocolの担当を止めて対象ファイルを凍結し、rootのscoped fmt後にprotocol crateだけを実行した。独立したserver所有処理の担当は別ファイルを編集中であり、この実行はserver/TUIをコンパイル・検証したものではない。

- `web-graph-pane-t1-server-v1`: exit0、379.161秒。server/TUI `cargo check --release --locked ... --tests` PASS。serverのledger10件、接続断/idempotency・接続断後の実Qwen命名/明示競合/自動名・起動失敗続行・監督失敗続行・候補差替の各1件、通常CLI `start_ws::` 5件、TUIの凍結確認1件がPASS（server20件+TUI1件、failed/ignored0）。共有protocol8件と合わせ29件。T1所有試験の不足は独立点検で検出し、追加待ち。

- `web-graph-pane-t1-ownership-v1`: exit0、225.434秒。追加した実PTYのDropと期限の限定試験は各1件PASS（failed/ignored0）。製品コードは前runから不変更。累計31件。
- `web-graph-pane-t1-fmt-v1`: `cargo fmt -- --check` exit0、5.638秒。

- `web-graph-pane-t1-terminal-failure-v1`: exit0、225.903秒。期限内でUnobservedを確定した予約への新鮮な実PTY観測を拒否し、Failed維持・Drop後の解放・同名再利用を1件PASS。製品コード不変更、failed/ignored0。累計32件。最後の試験追加は対象ファイルのscoped fmtとdiff checkで確認。

## 失敗の証跡

この限定確認では失敗していない。

## 受入状況

T1の結線は限定試験を通過。taskcheck R1/R2の所有試験不足は計3件の限定試験追加でrootが確認した。上限2回のため修正差分の独立再確認はD7に従いfresh finalへ引き継ぐ。全12ACはまだ未受入で、通常クライアントと正式結合・独立最終は未実行。T2/T3は未着手。
