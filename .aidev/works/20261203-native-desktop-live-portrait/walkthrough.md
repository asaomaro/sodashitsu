# レビューガイド: 作業状態と連動するネイティブ立ち絵

## 目的と利用経路

Linuxの `portrait --live` は、専用担当の状態を常時読める浮遊窓に表示する。状態監視だけで担当を操作せず、利用者が「会話を開く」を選ぶと独立した専用会話を開く。立ち絵を閉じても会話と担当は続く。

## 所有と確認点

- `crates/desktop-assistant/src/conversation/status.rs:37,80` は単一管理WS・接続世代と最新watchを所有する。GTKには表示状態と正常GETの確認フラグだけを渡し、操作ticketや会話本文は渡さない。正常Unknown/ChangedとRPC errorは別であり、launch時も最新フラグを再確認する。
- `crates/desktop-assistant/src/linux/live_portrait_window.rs:195,270,299` はGTK mainでtickとworkarea sourceを窓ごとに一つずつ管理する。tickは担当確定/可視/手動とシステムの許可がそろう時だけ。1秒のworkarea照合は可視中だけで、変更した場合に既存のfit/clampを呼ぶ。WMの領域変更がmonitor notifyへ届かない実例を修正した。
- 同ファイル `:382,416` は移動取消を実寸法で補正し、現在実行体の専用会話を直接spawnする。子slotとwaitの取消は窓所有、callbackは弱参照。子の正常/異常終了と起動失敗では再試行できる。
- 同ファイル `:726,810,875` はnative map/unmapとdestroyでソースを回収する。destroy後はwatchをabortしてGTK mainを終え、workerの停止をjoinする。独立会話を終了させる処理は持たない。

## 処理フロー

```mermaid
flowchart LR
  Start["live入口・固定URLと認証"] --> Worker["単一WS・GET監視"]
  Worker --> Watch["世代・表示状態・正常GET"]
  Watch --> GTK["GTK状態表示・tick制御"]
  WM["map/unmap・領域変更"] --> GTK
  Poll["可視中1秒・領域cache"] --> GTK
  GTK -->|"明示操作だけ"| Child["独立した専用会話"]
  GTK -->|"destroy"| Close["tick/source/watch解除・worker停止join"]
```

## 検証と限界

[正式テスト](test-result.md)の最後の表と外部worktree smokeが最終判定。関連Rust61件、固定通常三成果物と実GTK/WS/PTY、静的4素材、workareaの旧通常版負対照と同保存修正版replayを確認した。共有tapの接続は実socket所有PIDで区別する。

Linux X11/Openboxの単一実モニターで受け入れた。他OS・追加Linux/WSL・実外部モデル・音声や素材設定は別の残機能。内部tickの直接外部計測、同サイズ分岐の強制、閉じた旧socketへの応答配信を実測したとは主張しない。読解・Rust条件試験・実画面で確かめた範囲はtest-resultに区別した。
