# 要件 · 有界な端末入力とタイトル履歴の単体検証

## 背景 / 課題

Kitty 画像の検証で、VTE の OSC 単体試験が core と ANSI の両構成で同じ6件失敗した。Kitty 追加前の `7e5c96cc` でも失敗名と出力は一致した。Alacritty kernel の単体試験は `window_title` だけが失敗し、実装の履歴上限32件に対して試験は4,096件を期待していた。kernel の定数・push/pop・該当試験は `7e5c96cc` との静的照合で一致した。 [前作業の検証記録](../20261128-native-kitty-cli-images/test-result.md) [backlog](../../backlog/native-terminal-verification.md)

## 目的 / ゴール

開発者と CI が、有界な OSC 入力とタイトル履歴の現行契約を単体試験で確認できる。対象の単体試験群をすべて実行すると成功し、今後の契約違反を検知できる。

## ユーザーストーリー

- **US1** 開発者として、端末の入力処理やタイトル履歴を変更したときに、通常入力と資源境界の両方を検証したい。誤った OSC の適用やタイトル履歴の際限ない増加をリリース前に検知できる。（AC1、AC2、AC3、AC4）

## スコープ

- 対象は VTE の OSC 既存6件と Alacritty kernel の `window_title`。調査で確定した現行契約に沿って試験を整え、契約との不一致が確認された製品処理は必要な箇所を修正する。
- UI・新機能・新 SDK、旧版データの移行と旧版固有の互換挙動は対象外とする。 [Rust 版の移行方針](../../../docs/migration/policy.md)

## 機能要件

- OSC は最大16フィールドとビルド構成ごとの入力上限（`std` は64 KiB、`no_std` は指定容量）を守る。正常な BEL または `ESC` `0x5c` で完了し、上限超過・取消・不正終端では部分的にも適用せず、次の正常列を処理できる。 [native 端末の設計](../20261115-native-terminal-engine/design.md#parser--controlの完了所有)
- タイトル履歴は最大32件を保持する。上限を超える push で最古の項目を落とし、通常の push・pop・reset でタイトルを復元・初期化できる。32件の根拠は native 端末の設計、最古項目の扱いは現行 kernel の `push_title`。 [native 端末の設計](../20261115-native-terminal-engine/design.md#native-kernel-state--cell) [kernel の実装](../../../third_party/alacritty_terminal/src/term/mod.rs)

## 非機能要件 / 制約

- 通常の UTF-8、VT、OSC 1337、Kitty の処理、および `no_std` 対応と既存の資源上限を維持する。 [native 端末の設計](../20261115-native-terminal-engine/design.md) [Kitty の設計](../20261128-native-kitty-cli-images/design.md)
- 既存試験の削除・skip や、仕様の根拠を欠く期待値変更で失敗を解消しない。失敗ごとに期待する結果の根拠を記録する。
- 固定依存と既存 release target を使い、試験は隔離した入力および状態で実行する。 [リポジトリ規約](../../../AGENTS.md)

## 完了条件 (受け入れ基準)

- [x] AC1: OSC のフィールド数・入力容量の境界、終端と取消、次の正常列への復帰を単体試験で確認できる。背景の既存6件で使う入力と期待値を現行契約に照合し、対応する検証をすべて実行する。
- [x] AC2: `window_title` の単体試験で、最大32件、超過時の最古項目の除去、既存のタイトル設定・push・pop・reset の結果を確認できる。
- [x] AC3: 文書化された通常の検証入口から、固定依存を使って VTE の `std`/ANSI、`no_std` core、`no_std`/ANSI の各単体試験群と Alacritty kernel の単体試験群を全件実行でき、失敗・skip が0件となる。各構成と終了結果を記録する。
- [x] AC4: 通常の UTF-8／VT、既存の OSC 1337 と Kitty 画像の処理が、既存の関連試験で成功する。対象は native 端末および Kitty の設計に対応する試験とする。

## 未確定事項 / 確認したいこと

- OSC 6件それぞれの入力について、終端付近の C0/C1 バイトと途中の `ESC` の期待結果、容量境界のバイトの数え方、構成ごとの適用範囲を調査で確かめる。既存の期待値の追従漏れと現行契約に対する製品不具合の判定は未確定。
