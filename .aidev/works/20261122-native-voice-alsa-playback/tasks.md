# タスク · LinuxのALSAで合成音声を再生する

プロセスの所有とCLIの公開動作を個別点検し、実検証を横断と最終レビューで確認する。各タスクをローカルでコミットする。

- [x] T1 · ALSAのローカル出力をRustから所有する。
      対象: `crates/server/src/runtime/voice/`
      依存: なし
      AC: AC1, AC2, AC3
      既存のWAV検証、aplayの入力、終了結果、期限と所有プロセス群の回収を結線する。

- [x] T2 · 通常のRust CLIで読み上げを再生する。
      対象: `crates/server/src/bin/soda/voice.rs`、`docs/voice-core.md`
      依存: T1
      AC: AC1, AC2, AC3
      合成と再生の境界、ALSAのデバイス指定、SIGINT・SIGTERM、以前のWAV出力入口を確認する。

- [x] T3 · 実COREおよび隔離ALSAで結合試験を行う。
      対象: CLIのスモーク、ALSAの実出力と停止の検証
      依存: T1, T2
      AC: AC1, AC2, AC3
      実aplayと隔離PCMを使い、ソースWAVと記録PCM、失敗と復元、無関係な出力プロセス、WAV出力の回帰を観測する。
