# 判断記録: ネイティブ窓で録音して確認・保存または停止する（T10.03.audio-recording）

- **Win32 `waveIn` RAII と packed 構造体安全性**: Windows バックエンドは `windows-sys = "=0.61.2"` の `Win32_Media_Audio` を使い、`WaveInGuard` の `Drop` で `waveInReset` → `waveInUnprepareHeader` → `waveInClose` を必ず実行する。`WAVEINCAPSW` は packed 構造体のため `szPname` をローカル配列へコピーしてから UTF-16 変換し、未整列参照を回避した。
- **原子的非上書き保存と開始前検査**: `save_wav_exclusive` は `symlink_metadata` で親ディレクトリの存在・非 symlink・実ディレクトリおよび対象パスの非存在を確認した上で `OpenOptions::create_new(true)`（Unix は `0600`）で原子的に作成する。CLI の `record --out-wav` では録音開始前にも事前検査を行い、既存ファイルがある場合は録音を開始せず即時 exit `1` で拒否する。
- **Linux GTK3 録音窓の明確な状態機械**: `Idle` / `Recording` / `Reviewing` の 3 状態を明示し、停止後は必ず確認表示（サンプル数・長さ ms・ピーク絶対値）を経て明示保存または取消を選べるようにした。窓を閉じる際は進行中の録音スレッドへ `Cancel` を送り合流してから終了する。
- **非対象範囲**: macOS（AVAudioEngine / CoreAudio 実機）は別範囲として文書化した。
