# 調査 · 検査用中継の影響

## A1 · 現行経路

`tools/perf/linux_tab_idle.py::observed_tab` は動作試験用 `scripts/smoke_terminal_tab.py::viewer` を使い、Rust側だけが検査用中継を通る。`scripts/smoke_terminal_viewer.py::ManagementHandler.forward` はサーバーのWSをメッセージ単位で送る。`tools/perf/linux_node_idle.py::observed_node_tab` の固定Node版は直接つなぐ。中継のCPU集計からの除外では、この中継によるTCPとバイナリの待ち方の変化は解消しない。

## A2 · 固定成果物を使った診断

固定した同じRust成果物の1・9・32ペインで、旧中継と中継の下流にTCP_NODELAYだけを加えた診断を比較した。p95は旧中継47.9〜49.1ms、変更後1.9〜2.8ms。別の実験では、実TUIをサーバーに直接つないだ。実TTYと同じ保存条件で旧値を再現できる。これらは診断のための隔離実行で、正式比較の数値は使っていない。入力、画面と実際に開くTCP接続を直結の正式採取でも確かめる。

## A3 · 経路証明

実プロセスの `/proc/PID/fd` と同じ隔離ネットワークの `/proc/PID/net/tcp` から、稼働中のTCPソケットをinodeで照合できる。実サーバー側と各接続元の両アドレス・ポートを照合する。固定Node版の通常TUIおよび寸法保持ヘルパーも同じ方法で点検できる。Rust側の寸法保持用接続は採取プロセスが所有する。
