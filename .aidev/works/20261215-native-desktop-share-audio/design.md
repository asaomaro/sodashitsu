# 設計: Linux X11 実機デスクトップ共有のシステム音声配信・停止（T8.16.audio）

## AC 対応
- AC1: §1 プロトコル、§2 サーバー、§4 Web UI
- AC2: §3 Linux X11 ヘルパー、§4 Web UI、§5 検証方針
- AC3: §5 検証方針（進捗台帳同期・`aidev smoke`・独立最終レビュー）

## 1. プロトコル（`crates/protocol/src/desktop_view.rs`）
- `Policy` に `#[serde(rename = "allowAudio", default)] pub allow_audio: bool` を追加（既定 `false`）。`SetPolicy` 側の `UpdatedPolicy` も `#[serde(rename = "allowAudio", default)]` とし、既存クライアントが 3 フィールド送信しても `allow_audio = false` として安全に受理する。
- `ViewerMessage` に `#[serde(rename = "audio_control")] AudioControl { enabled: bool }` を追加。
- `AudioPacket` エンコーダ/バリデータ（定数 `AUDIO_MAGIC = *b"SDAU"`, `AUDIO_MAX_BYTES = 8192`）を追加し、`desktopAudio.ts` と完全一致する不変条件を強制する:
  - `generation >= 1`（`u32 BE`）
  - `seq >= 1`（`u32 BE`）
  - `timestamp_ms` は `0..=MAX_SAFE` の整数（`u64` を `f64 BE` へ変換。負数・非整数・`> MAX_SAFE` は拒否）
  - `data`: `1..=AUDIO_MAX_BYTES` bytes（48kHz stereo S16LE は 4 byte 境界整列）
  - ヘッダ: `[b'S', b'D', b'A', b'U', 1, 0, 0, 0]` + `generation(4)` + `seq(4)` + `timestamp_ms(8)` + `data`。

## 2. サーバー（`crates/server/src/runtime/desktop_share.rs`, `desktop_share/{session.rs,helper.rs,worker.rs}`）
- **`session.rs`**:
  - `audio_capable: bool`, `audio_enabled: bool`, `audio_generation: u32` を追加。
  - `audio_ready(policy, source)` は `Phase::Viewing` 以外および `source && !policy` を拒否し、`audio_capable = policy && source` を設定する。
  - `audio_control(enabled)` は `Phase::Viewing | Phase::Controlling` 以外を拒否し、`audio_generation.checked_add(1)`（0 をスキップ、オーバーフロー拒否）で世代を更新、`audio_enabled = enabled && audio_capable` を返す。
  - `Session::close()` で `audio_enabled = false` にリセットする。
- **`helper.rs`**:
  - `parse(..., policy_input, policy_clipboard, policy_audio)` に `policy_audio: bool` を追加。
  - `Ready` に `#[serde(rename = "allowAudio", default)] allow_audio: bool` を追加し、`v.allow_audio && !policy_audio` を拒否する。
  - `audio_status`（`state`: `"starting" | "running" | "unavailable" | "stopped"`）および `audio`（`generation >= 1`, `seq >= 1`, 整数 `timestamp` in `0..=MAX_SAFE`, base64 `data` 1..=8192 bytes・4 byte 整列）は `!policy_audio` なら拒否し、`AudioPacket` へ組み立てて `Message::Audio { generation, packet }` / `Message::AudioStatus { state }` を返す。
- **`worker.rs`**:
  - `native_platform() == "linux-x11" && gate.admitted.policy.allow_audio` のとき**だけ**、`--allow-audio` フラグ、および `PULSE_SERVER`・`SODA_DESKTOP_AUDIO_SOURCE`（設定時）をヘルパーへ渡す。`linux-portal` には `--allow-audio` を渡さず既存の Portal 経路を非退行に保つ。
  - `HelperCommand::Configure` に `allow_audio: bool`（`linux-x11 && policy.allow_audio`）、`HelperCommand::AudioControl { enabled: bool, generation: u32 }` を追加する。
- **`desktop_share.rs`**:
  - `Configure` に `allow_audio: snapshot.policy.allow_audio && worker::native_platform() == "linux-x11"` を渡す。
  - `helper::Message::Ready` 処理で `state.audio_ready(snapshot.policy.allow_audio, allow_audio)` を検証し、下流 `ready` JSON へ `"allowAudio": allow_audio` を含める。
  - `ViewerMessage::AudioControl { enabled }` 処理: `!state.audio_capable()` かつ `enabled == true` の場合はヘルパーへ `enabled: true` を送らず短絡して視聴者へ `{"type":"audio_status","state":"unavailable"}` を返す。有効な場合は `state.audio_control(enabled)` の `(generation, effective)` をヘルパーへ送信する。
  - `helper::Message::AudioStatus { state }` は視聴者へ `{"type":"audio_status","state":state}` として転送する。
  - `helper::Message::Audio { generation, packet }` は `state.audio_enabled()` かつ `generation == state.audio_generation()` のときだけバイナリ WS フレームとして配信し、停止後・旧世代の遅延チャンクは破棄する。

## 3. Linux X11 ヘルパー（`crates/server/assets/desktop/linux-x11-helper.py`）
- `--allow-audio` フラグと `configure.allowAudio` を追加し、`ready` へ `"allowAudio": allow_audio` を含める。
- 音声ソース選定: `SODA_DESKTOP_AUDIO_SOURCE` が指定されている場合は正規表現 `^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$`（先頭 `-` 不可）で検証し、不正値は拒否して `audio_status: unavailable` を返す。未指定時は `RDPSink.monitor` を試行し、起動失敗・即時 EOF の場合は `default.monitor` へフォールバックする。
- `audio_control { enabled: true, generation }` 受信時: `allow_audio` が真なら既存 `audio_proc` を `_reap_proc()` で必ず回収したうえで、固定 argv `/usr/bin/ffmpeg -hide_banner -loglevel error -f pulse -i <source> -ac 2 -ar 48000 -f s16le -` を `stdin=DEVNULL, stdout=PIPE, stderr=DEVNULL` かつ `os.set_blocking(stdout_fd, False)` で起動する。
- メインループの `select.select` に `audio_proc.stdout` fd を組み込み、非ブロッキング読み取りバッファから 3840 byte（20ms @ 48kHz stereo S16LE）単位で切り出し、`generation >= 1`, `seq >= 1`, 整数 `timestamp = int(time.time() * 1000)` で `{"type":"audio",...}` を送出する。予期せぬ `ffmpeg` EOF 時は `audio_proc` を回収し `audio_status: stopped` を送出して映像共有セッションは継続する。
- `audio_control { enabled: false }`、`stop`、EOF、例外、および `main()` の `finally` で必ず `_reap_proc(audio_proc)` により `ffmpeg` を停止・回収し、`audio_status: stopped` を送出する。

## 4. Web UI（`web/`）
- `web/src/desktop-settings.ts`, `web/candidate/native-desktop-port.ts`: `allowAudio?: boolean` を許可・伝播する。
- `web/adopted/packages/web/src/components/DesktopSettings.vue`: `システム音声の共有を許可` チェックボックスを追加（`linux-x11` で有効）し、`save()` で `allowAudio` を送信する。
- `web/adopted/packages/web/src/components/RemoteDesktopWindow.vue`: `ready.allowAudio` を保持し、`linux-x11` 共有時に音声トグルボタン（「音声を聞く」/「音声を停止」）を表示、`audio_control` 送信および受信 `"SDAU"` バイナリ PCM パケットの Web Audio API 再生を行う。

## 5. 検証方針
- 単体試験: `crates/protocol`（`desktop_view`）および `crates/server`（`desktop_share`）で `allowAudio` ポリシー・`audio_control`・`"SDAU"` パケット境界（`generation >= 1`, `seq >= 1`, 整数 `timestamp`, 4 byte 整列）・Portal 非退行を検証。
- 実機 E2E スモーク（`scripts/smoke_desktop_share_audio.py`）: Xvfb `:98` + 実 `PULSE_SERVER=unix:/mnt/wslg/PulseServer` 上で `RDPSink` へ 440Hz サイン波を再生し、以下すべてを検証する:
  1. `allowAudio: true` での非無音 `"SDAU"` PCM 受信（ピーク振幅 > 0、ヘッダ検証）
  2. `audio_control { enabled: false }` での即停止＆残存 `ffmpeg == 0`
  3. 音声配信中の `enabled: false` 設定変更での WS 切断＆残存 `ffmpeg == 0`・`linux-x11-helper.py == 0`
  4. WS `stop` / 切断時の残存 `ffmpeg == 0`・`linux-x11-helper.py == 0`
  5. `allowAudio: false` 時の `audio_control { enabled: true }` 拒否（`audio_status: unavailable`、PCM 非配信、`ffmpeg == 0`）
  6. 実 Chromium Vue（`DesktopSettings` 音声許可チェックボックス＋`RemoteDesktopWindow` 音声トグル、`pageErrors == 0`）。
