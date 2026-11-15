# 決定記録

## D1: 現在のnative runtimeへTLSを直接追加
- 背景: Linux loopback startup sliceはd86b5f1で着地、親T4はTLS/LAN未完了。
- 決定: 明示証明書/key/公開名と検証済client trustを実装し、失敗をplainへ落とさない。plain loopbackは通常機能として維持。旧Node設定reader/初回切替/自動発行は作らない。
- 理由: 実起動済みのstate/auth/IO/停止を使い、別API/別資格情報モデルを作らない。
- 影響: research/architecture必須、root一次照合、重要taskcheck/外部smoke/fresh final。完了後は実PTY/Vueへ継続。

## D2: ringと明示公開hostを採用
- 決定: rustls/tokio-rustlsのdefaultを無効化しring/std/tls12のみ。PEMはpki-types内蔵。独自CAはonly trust、通常はOS trust。公開hostは明示max8。
- 理由: 不要なprovider/codecを同梱せず現在のRust IOに直結する。Bun/JS bridge/旧TLS設定readerは不要。
- 影響: 64TCP/8handshake/5sの所有、Secure cookie/CLI検証を同時に更新。

## D3: CLI provider選択
- reqwest通常OS verifierを維持するため、単一用途CLI processでring providerをexplicit installし失敗を成功扱いしない。serverはglobal providerに依存しないbuilder。platform verifierの不要な直接依存や独自trust実装を避ける。

## D4: 実process TLS試験の配置
- T2のactualprocess受入用scriptをscripts/smoke_server_tls.pyへ置き、debug binaryで確認。T3では同じscriptをrelease入口へ結線し重複した試験実装を作らない。調査A4の範囲内で追加探索なし。

## D5: testメトリクスの標準キーへの訂正
- test承認の初回でtests_passed/tests_failed/tests_skippedと誤ったキーを渡した。CLI approve test passed=54 failed=0 skipped=0で標準キーを記録し直した。raw試験は再実行せず、server42/CLI12のunique合計54を報告する。
