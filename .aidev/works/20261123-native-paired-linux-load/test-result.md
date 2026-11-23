# テスト結果 · 同条件でLinuxの端末出力負荷を測る

2026-11-23 15:15:49–15:22:41 JSTに、WSL2の直結で両版の18試行を完了した。1・9・32の実PTYを132列43行、履歴5000に揃え、第一ペインから同じANSI corpus 1MiBを64KiB/秒で16秒かけて送った。すべての試行で外側TTYの最終マーカーを照合し、出力が見えた後までCPUを採取した。4KiB書込み256回、最遅3.337ms、書込み終了から最終描画まで最大40.731ms。両版とも実TUIと寸法保持の管理2接続を実サーバーに直接つなぎ、開始前と終了時のソケット所有を照合した。

| ペイン数 | Node PSS (MiB) | Rust PSS (MiB) | PSS削減率 | Node CPU | Rust CPU | CPU予算 |
|---:|---:|---:|---:|---:|---:|:---|
| 1 | 243.58 | 46.51 | 80.9% | 8.486% | 16.194% | 超過 |
| 9 | 256.22 | 67.77 | 73.5% | 9.790% | 15.841% | 超過 |
| 32 | 280.40 | 123.85 | 55.8% | 10.225% | 15.821% | 超過 |

全6マニフェストが有効。PSSは1秒ごとのサーバー＋TUIの合計の中央値、CPUは1論理コア100%で採取全区間の時間加重平均。PSSはNode版の70%以下を全条件で満たした。CPUはNode版以下の予算を全条件で超過した。この作業の測定は有効。親T11.02とAC14の負荷CPUは未達として、[別作業](../20261123-native-terminal-load-cpu/research.md)で調査・改善する。

AMD Ryzen AI 9 HX 370、WSL2 Linux 6.6.87.2、論理CPU20–23、Windows Balanced電源が前後で一致した。固定Node版 `176b20258b2082fa92b70abebc07e08e3023caef`、Node.js 26.13.1、ビルド証跡SHA-256 `13efd7cbefe2fccf92e9ac4627cfafafe7441b4335ccb48a9b12c04846041e6f`。固定Rust版 `eed0a514e95c35c66b27b4f36be07ad8e4d88446`、rustc 1.100.0、SHA-256 `a98b28b0d9e3d80ec66ef98692bda7cc9854a4f9e25faee9b58d7f76b24502ed`。採取コード `57ec24e1`。 [全生データ](evidence/formal-direct-load-wsl2.json.gz) の展開後SHA-256は `bbb271dedcefa5e4be372684bc917fd06de9de15abb3d521edab0494b6d2f4a1`。旧測定の[中継付き生値](../20261123-native-paired-linux-direct/evidence/with-relay-load.json.gz)は経路が片側だけ異なるため、上表の比較から外した。

各条件の第一ペインだけがコーパスを出力する。他のペインを含む全ペインで同時に同量を出す負荷や、問い合わせ・リサイズ・再接続、他OS、製品全体は別の条件。
