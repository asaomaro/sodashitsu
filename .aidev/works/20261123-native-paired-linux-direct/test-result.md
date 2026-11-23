# テスト結果 · WSL2の性能測定を両版直結に揃える

同じ固定Rust成果物で中継あり、TCP_NODELAYを加えた中継、直結を比較した。1・9・32ペインの打鍵p95は中継47.9・49.1・48.7ms、直結1.9・1.6・3.4ms。Node版の診断も固定実行物で記録した。 [打鍵の全診断値](evidence/transport-typing-diagnostic.jsonl.gz)

実ポートの所有検査を追加して直結に揃えた。初回のNodeではログイン用HTTP TCPが両クライアントに一時残り、2本の条件に合わなかった。1ペインの実ポートでは開始準備から4秒でWS各1本へ収束した。最大8秒の事前収束を追加し、採取終了時も直結2本を即時確認する。Rust側には待機の追加がない。[初回の不適格試行](evidence/initial-direct-typing-sockets.json.gz) [Nodeのポート確認](evidence/node-login-socket-settlement.log.gz)

固定採取コード `57ec24e1` でPythonの63試験を実行し、直結打鍵6群と直結負荷18試行、アイドル短縮6条件、連続負荷短縮6条件を通した。短縮の連続試行でもコーパス1MiBを超えて再生し、同じ実TTYで最後のマーカーを確認した。17秒の短縮は30分の結果に含めない。アイドルの正式再採取は15:26:02 JSTから進行中。連続負荷はこの後に同じCPUで実行する。
[打鍵正式値](../20261123-native-paired-linux-input-latency/test-result.md) [負荷正式値](../20261123-native-paired-linux-load/test-result.md) [アイドル短縮](evidence/idle-quick-r2.json.gz) [連続負荷短縮](evidence/stability-quick-r2.json.gz)

旧アイドルは[元の作業](../20261123-native-paired-linux-idle/test-result.md)、[旧負荷](evidence/with-relay-load.json.gz)、[旧打鍵](evidence/with-relay-typing.json.gz)、[旧連続負荷の打ち切り](evidence/interrupted-stability.jsonl.gz)を保持した。旧連続負荷は最初の試行を中断し、完了した標本群は無い。直結でも残ったCPU差は[個別の時間診断](evidence/transport-load-cpu-diagnostic.jsonl.gz)と[改善作業](../20261123-native-terminal-load-cpu/research.md)で扱う。
