# Decisions: 20261216-20261217-native-tui-extra-input (`T9.02.extra-input`)

## D1. Kitty 修飾子ビットマスクの扱い（ロックビット除去・非表現修飾ビット拒否）
- **決定**: Kitty 修飾子 `1 + bitmask`（1..=256）のうち `CAPS_LOCK(64)` と `NUM_LOCK(128)` のみを除去し、`SHIFT | ALT | CONTROL | META` を保持する一方、既存の端末入力契約テスト（`extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes` の `\x1b[97;17u`）と整合させて `HYPER(16)` / `META_KITTY(32)` 等の非表現非ロック修飾ビットは破棄（`None`）する。
- **理由**: CapsLock/NumLock 有効時の通常入力・ショートカットを通しつつ、既存テストを破壊せず `Hyper+q` 等の誤ローカルバインドも防ぐため。

## D2. 関連テキスト（associated text）フィールドの制御文字拒否
- **決定**: `CSI code;mod;text u` の第 3 フィールドは空または非制御 Unicode コードポイント列（`!c.is_control()`）のみを受理する。
- **理由**: Kitty プロトコル仕様（印刷可能文字の関連テキスト）に合致させ、既存の不正フレーム拒否テスト（`\x1b[97;5;1u`）との互換性を維持するため。

## D3. 実環境スモークの隔離実行方式
- **決定**: IBus/Mozc は `run_isolated_ime` + 隔離 `ibus-home`（`ibus_config.textproto` に `active_on_launch: true` 明記）で、Wayland はユーザ空間隔離展開した Ubuntu 公式 `sway 1.9` / `foot 1.16.2` / `wtype 0.4`（`/tmp/soda-wayland-tools`）上で `CSI > 3 u` を有効化して検証する。
- **理由**: ホストの稼働中 IME・デスクトップ・システムパッケージを一切変更せず、実バイナリ・実 PTY・実 Wayland コンポジタ／端末で AC1〜AC3 を再現可能に証明するため。
