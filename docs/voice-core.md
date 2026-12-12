# LinuxでVOICEVOX COREからWAVを生成する

`soda voice synthesize` は、指定したVOICEVOX COREと既存Pythonワーカーを使って日本語の読み上げ用WAVを生成します。PythonとCORE、ONNX Runtime、辞書、使用する話者モデルの導入先を指定してください。Rust版のPython資産ディレクトリは `crates/server/assets/voice-core` です。

```sh
voice_home="$HOME/.local/share/sodashitsu/voice-core"
soda voice synthesize \
  --python /usr/bin/python3 --python-path "$voice_home/python" \
  --assets-dir "$PWD/crates/server/assets/voice-core" \
  --runtime-dir "$voice_home/runtime" --data-dir "$HOME/.local/share/soda-rust/voice-data" \
  --core-version 0.17.1 --speaker 8 --text 'こんにちは。' --output hello.wav
```

Python環境へCOREと依存モジュールを導入済みなら、`--python-path` は省略できます。`--data-dir` には辞書やプリセットなどの可変データを置きます。`--output -` ではWAVが標準出力に、診断は標準エラーに出ます。

CLIは合成とワーカーの正常終了を確認してから出力します。ファイルには完成したWAVを一度に配置します。`Ctrl+C` やSIGTERMで取り消すと、処理中のワーカーと推論子を回収して終了します。起動設定と合成の状態は、CLIが表示する診断で確認できます。

## Linuxの出力先へ再生する

同じ構成で `soda voice speak` を実行すると、合成したWAVをALSAで再生します。上の例の `synthesize` を `speak` に替え、`--output hello.wav` を省きます。システムの `aplay` が必要です。普段の出力先はALSAの既定デバイスです。別の出力先を使う場合は `aplay -L` で名前を確認し、`--device NAME` に指定します。

再生中のCtrl+CとSIGTERMは、再生を停止し、実行した出力プロセスを回収してからそれぞれ終了コード130と143を返します。出力に失敗した場合は標準エラーに診断を表示します。再生の期限は130秒で、期限に達すると終了コード124を返します。

## WSL2 + WSLg での音声合成と再生

既検証の Linux ALSA 環境（`T10.04.playback`）とは区別した追加提供環境として、WSL2 + WSLg（`PULSE_SERVER=unix:/mnt/wslg/PulseServer` および PipeWire 経由の ALSA 出力）でも `soda voice synthesize` および `soda voice speak` に対応します。

- 必要要件: `aplay`（`alsa-utils` 等）が `PATH` から実行可能であること。`aplay` が存在しない場合は終了コード 1 と標準エラー（`could not start ALSA playback (aplay)`）を返します。
- 対応デバイス: WSLg 環境の `aplay -L` で列挙される `default`・`pipewire`・`null` を利用でき、`--device NAME` で明示指定できます。存在しないデバイス名を指定した場合は終了コード 1（`Check the output device`）で拒否します。
- 停止と回収: 再生中の `Ctrl+C`（SIGINT）・`SIGTERM` はプロセスグループ単位で出力プロセスを停止・回収し、それぞれ終了コード 130・143 を返します。停止後も同じデバイスで次の再生を再実行できます。
- 除外・非対応境界: 自動検証では物理スピーカーへの実音声鳴動を行わず、隔離 ALSA での全 PCM 照合・`--device null` 実合成再生・無音 WAV による実機 WSLg `default`/`pipewire` 経路疎通までを対象とします。WSLg 非搭載環境（WSL1 や `/mnt/wslg/PulseServer` 不在の WSL2）は非対応です。
