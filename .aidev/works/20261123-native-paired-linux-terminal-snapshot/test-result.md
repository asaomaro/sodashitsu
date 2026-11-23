# テスト結果 · WSL2の初回端末スナップショット

2026-11-23 18:35:26–18:36:27 JSTに、固定Node版の `pane.subscribe` と固定Rust版の `pane_subscribe` を実サーバーの通常管理WebSocketへ直接送った。要求を書き込む直前から、Nodeの完全なバイナリSNAPSHOTまたはRustの初回 `terminal_commit` を読み終えるまでを測った。受信後の検証・描画・ACKと購読解除は計時の外に置いた。

| 実ペイン数 | Node p95 ms | Rust p95 ms | Rust上限 ms | 判定 |
|---:|---:|---:|---:|:---|
| 1 | 2.785 | 1.154 | 7.785 | 合格 |
| 9 | 2.279 | 1.508 | 7.279 | 合格 |
| 32 | 2.144 | 1.473 | 7.144 | 合格 |

- AC1合格。両版を同じ132列×43行、設定履歴上限5000、実履歴0で起動した。各条件の第一ペインを選び、通常バッファの43行、先頭行のマーカー、カーソル可視と位置を照合した。Nodeの対応するペイン、Rustの対応するpane/runと初回シーケンスを試行毎に確認した。
- AC2合格。各組は暖機3回、125ms間隔で本試行30回。失敗0、全6組で比較適格だった。p95は昇順29番目、上限は `max(Node×1.10, Node+5ms)`。
- AC3合格。各組の通常TUI、寸法保持、採取の3本について、全接続とサーバー側受け口のソケット・所有プロセスが採取前後で一致した。比較条件は同じWSL2、AMD Ryzen AI 9 HX 370、論理CPU16–19、Windows Balanced電源で、電源の照会出力も前後で一致した。

固定Node版は `176b20258b2082fa92b70abebc07e08e3023caef`、Node.js 26.13.1、ビルド証跡SHA-256は `13efd7cbefe2fccf92e9ac4627cfafafe7441b4335ccb48a9b12c04846041e6f`。固定Rust版は `3eb815fd3fc1a37b48e81b3e300e885548d0b81e`、rustc 1.100.0、実行物SHA-256は `ffdaa9e6513a49f4317a6189becc7ed71e6e72fbd632b1860da3223c4c5fa579`。正式な採取コードは `9b2c81be`。

この試験の応答ペイロード合計はNode 47バイト・1フレーム、Rust 66,757バイト・3フレームだった。受信速度の結果はローカル直結で得た。履歴がある画面、狭帯域の接続、描画完了、起動、他OSの値はここでは測定していない。

[初回と正式採取の全生データ](evidence/wsl2-direct-terminal-snapshot.tar.gz) に両方の試行順、全予定枠、接続、画面、バイナリの由来、採取コマンド、電源の確認を収録した。展開した正式 `formal-paced.json` のSHA-256は `f9e40ed1cd505a64a32b84003b96fa3b6d8fdb94019c3304167392feafd3d886`、ジャーナルは `e993cb4d531adef0caa5bda1385f3277bc89efa79e8f2b7f711ba13061d9b31e`。

## 失敗の証跡

最初の80ms間隔では、現行Rustの20件/秒を超える21件目の管理要求で切断した。3組とも有効6件と残り24枠を保存した。このラウンドの予算判定は保留し、次の固定条件で両版全件を新たに採取した。出力は以下のとおり。

```text
$ bash /tmp/soda-snapshot-paired.cU65J0xk/run.sh /tmp/soda-snapshot-paired.cU65J0xk/fixed formal
round 1, 1 pane(s), reference: sampled
round 1, 1 pane(s), candidate: close that subscription: unexpected data after snapshot unsubscribe
round 1, 9 pane(s), candidate: close that subscription: unexpected data after snapshot unsubscribe
round 1, 9 pane(s), reference: sampled
round 1, 32 pane(s), reference: sampled
round 1, 32 pane(s), candidate: close that subscription: unexpected data after snapshot unsubscribe
```

起動確認の初回は実行権のない採取スクリプトを直接指定して終了126となった。同じファイルを `bash` から起動するよう検証環境の一時設定を直した。

```text
smoke: 20261123-native-paired-linux-terminal-snapshot
$ PYTHONPATH=./scripts:./tools/perf PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tools/perf -p 'test_*.py'
......................................................................
----------------------------------------------------------------------
Ran 70 tests in 0.614s

OK
$ /tmp/soda-snapshot-paired.cU65J0xk/run.sh /tmp/soda-snapshot-paired.cU65J0xk/final smoke-quick --quick
sh: 1: /tmp/soda-snapshot-paired.cU65J0xk/run.sh: Permission denied
smoke: fail (exit 126, 2 本)
```

## 起動確認

製品の起動入口の追加はなく、採取ツールの新しいシナリオは分離したチェックアウトで本物の両版へ接続する短縮検証を実行した。

```text
smoke: 20261123-native-paired-linux-terminal-snapshot
$ PYTHONPATH=./scripts:./tools/perf PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tools/perf -p 'test_*.py'
......................................................................
----------------------------------------------------------------------
Ran 70 tests in 0.629s

OK
$ bash /tmp/soda-snapshot-paired.cU65J0xk/run.sh /tmp/soda-snapshot-paired.cU65J0xk/final smoke-quick --quick
round 1, 1 pane(s), reference: sampled
round 1, 1 pane(s), candidate: sampled
round 1, 9 pane(s), candidate: sampled
round 1, 9 pane(s), reference: sampled
round 1, 32 pane(s), reference: sampled
round 1, 32 pane(s), candidate: sampled
smoke: pass (exit 0, 2 本)
```
