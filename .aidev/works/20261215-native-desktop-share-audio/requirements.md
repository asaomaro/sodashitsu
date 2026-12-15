# 要件定義: Linux X11 実機デスクトップ共有のシステム音声配信・停止（T8.16.audio）

## 目的
`T8.16`（リモートデスクトップ共有と操作）の唯一残るマイルストーン `T8.16.audio`（「共有先の音を聞く」）を実装・実機検証して受入し、`T8.16` を完全受入（5/5）とする。

## 対象範囲
- マイルストーン: `T8.16.audio`（`docs/migration/progress.json`、重み `1/5`）
- 対象環境: Linux X11 + PulseAudio（WSLg `/mnt/wslg/PulseServer` の `RDPSink.monitor` を含む）

## 受入基準
- **AC1（ポリシー・プロトコル・権限境界）**:
  - `Policy` に `allowAudio: bool`（既定 `false`）を追加し、既存の 3 フィールド設定ファイル・クライアント互換（`allowAudio` 省略時は `false`）を維持する。
  - `ViewerMessage` に `audio_control { enabled: bool }` を追加し、`allowAudio: false` のセッションでは音声開始を拒否（`audio_status: unavailable/stopped` またはフレーム非配信）し、ヘルパーへ `--allow-audio` / `PULSE_SERVER` を渡さない。
  - バイナリ音声パケットは既存プロトコル `desktopAudio.ts` と同じ `"SDAU"` ヘッダ（24 byte + PCM 48kHz stereo S16LE、最大 8192 byte）で厳格検証する。
- **AC2（実機音声キャプチャ・配信・停止・プロセス回収）**:
  - 実 PulseAudio（`RDPSink` へ 440Hz 実サイン波を再生し `RDPSink.monitor` から取得）経由で非無音の `"SDAU"` PCM チャンクが WebSocket 視聴者へ配信されること。
  - `audio_control { enabled: false }`、`enabled: false` 設定変更、および WS 切断・`stop` で直ちに音声配信が止まり、残存 `ffmpeg` / `linux-x11-helper.py` プロセスが 0 件であること。
  - 実 Chromium Vue（`DesktopSettings` の音声許可チェックボックスおよび `RemoteDesktopWindow` の音声トグル）が `pageErrors == 0` で動作すること。
- **AC3（台帳・回帰・独立レビュー）**:
  - `T8.16.audio` を `accepted` に同期して `T8.16` を `受入済`（5/5）へ更新し、`migration-progress.py --check --previous`、`aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`aidev verify --strict` を通す。
