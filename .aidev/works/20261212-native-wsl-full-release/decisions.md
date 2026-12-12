# 意思決定記録: 20261212-native-wsl-full-release（T11.01.wsl-full / T11.03.wsl-full）

## D1: `scripts/package-linux.py` 既定コア形式の不変維持と `--full` / `--prebuilt-dir` 拡張
- **決定**: `scripts/package-linux.py` の既定動作（アーカイブ名・メンバー集合・`manifest.json` キー集合）を一切変更せず、`--full` で `soda-desktop-assistant`・`soda-desktop-webview`・`share/sodashitsu/voice-core/` を追加同梱し、`--prebuilt-dir` で固定 release バイナリーを再利用できるようにした。
- **理由**: 既受入の `T11.01.wsl-core` / `scripts/smoke_linux_release.py` との完全互換を保ちながら、数分掛かる不要な再ビルドを避けて固定 release バイナリーを高速・決定論的にパッケージングするため。

## D2: 起動障害復旧テストでの状態非破壊証明
- **決定**: 占有ループバックポートへの `--listen` 指定で `bin/soda serve` を非 0 終了させ、状態ディレクトリ配下全ファイルの SHA-256 が起動失敗前後で完全一致することを確認した上で、同一状態で再起動してワークスペース・承認済み拡張・デスクトップ設定・新規 PTY の完全復旧を検証した。

## D3: 残余段階の扱い
- **決定**: `T11.01.wsl-full` と `T11.03.wsl-full` のみ `accepted` とし、残余 `T11.01.*`/`T11.02.*`/`T11.03.*` は `remaining` を維持する。
