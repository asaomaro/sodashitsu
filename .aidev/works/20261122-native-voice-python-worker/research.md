# 事前調査 · 既存Python音声合成とRustの所有

## 固定TypeScript版の境界

比較元は `176b20258b2082fa92b70abebc07e08e3023caef`。

- `packages/server/src/voice/VoiceResident.ts::CoreProcess` がPythonを固定引数で開始し、最初の1行にruntimeDir、dataDir、version、threads、accelerationModeを送る。準備行のready、version、gpuで受付を始め、要求は `{"id":UUID,"request":{…}}`、取消は `{"cancel":UUID}`。応答はid、ok、resultまたはerrorを含む。
- `packages/server/assets/voice-core/resident.py` は親Pythonとネイティブ推論を実行する子Pythonを分離する。標準入力のリースが閉じると親が推論子を止める。受理した `{"shutdown":true}` は子の通常停止を指示する。親は推論子の終了値を待つ。
- `packages/server/assets/voice-core/dispatch.py::execute` は `{"operation":"synthesize","speaker":8,"text":"…"}` を、同じCOREのクエリ生成と合成に通し、 `{"kind":"bytes","mime":"audio/wav","base64":"…"}` を返す。 `packages/desktop-assistant/src/voicevox.ts::synthesizeVoicevox` はデスクトップ再生用WAVを12 MiBまで検証する。
- 凍結版のPython資産ディレクトリはライセンスとAPI定義を含む29ファイル。Rustの通信層を加える場合も、Python側のソースとライセンスはそのまま置ける。

## 現行Rustで使える部品

- `crates/server/src/runtime/child_group.rs::ChildGroup` はLinuxの所有する子を、PIDが再利用される前にプロセス群へ終了を送り、親を回収する。 `runtime/agent_summary/executor/process.rs::capture_metadata` は標準入力を開いたまま応答を読む通常利用例。
- `crates/server/src/bin/soda.rs::main` と `Signals` がCLI引数、終了結果と停止シグナルを扱う。Tokioの標準管は `ChildStdin::from_std` と `ChildStdout::from_std` で、既存の所有した子から変換できる。
- `crates/extension-host/src/lines.rs::LineReader` は拡張の4 MiBの行上限を持つ。12 MiBのWAVのbase64を含む音声応答では別の容量が必要。

## 実装時の注意

初回は正式READYまで受け付けない。音声応答は認識した要求ID・成功包み・WAV形式を確かめる。要求を途中で取り消した時は、その途中のJSONや後から届く応答を次へ渡さない。プロセス終了が確定するまで所有者を維持する。

## 実環境で確認したこと

既に導入されているローカルのVOICEVOX CORE 0.17.1、ONNX Runtime、models、dictを読み、Pythonソースと状態ディレクトリだけを一時環境へ用意した。固定の `resident.py` を実行し、CPUの準備応答を受け、同じプロセスで話者8の2文を合成した。実WAVは24 kHzの22,528フレームと30,464フレームで、PCMに非ゼロのサンプルがあった。 `{"shutdown":true}` で親が終了コード0を返した。前試行で標準入力を直接閉じるとリース取消で終了コード1になった。実験ログは `/tmp/soda-native-voice-python-graceful.log` と `/tmp/soda-native-voice-python-pilot.log`。
