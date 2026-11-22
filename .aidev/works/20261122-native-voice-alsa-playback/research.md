# 事前調査 · Linuxでの音声再生

- 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/desktop-assistant/src/voicevox.ts::playWav` はLinuxで `aplay -q` を起動し、WAVを標準入力に送る。AbortSignalで停止し、子のcloseを待つ。Windows・macOSの再生分岐は別に持つ。
- 現行Rustの `runtime::voice::Worker` は型付きでWAVを返し、 `soda voice synthesize` はPythonと推論子を回収した後に出力する。引数、終了コード、既存共有の `runtime::child_group::ChildGroup` を利用できる。
- 実環境のALSA設定にnullデバイスがある。Ubuntuの `alsa-utils` を一時ファイルへ展開し、Rust CLIが実Python CORE 0.17.1で出した日本語WAVを `aplay -D null -q` へ標準入力で渡すと退出0だった。システムへのパッケージ追加や利用中のスピーカーへの出力を伴わずに、Linux再生経路を確認できる。
