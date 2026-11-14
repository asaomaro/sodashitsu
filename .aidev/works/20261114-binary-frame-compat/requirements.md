# 要件: 最初の Rust binary frame 互換実装

## 背景 / 課題

全体移行の W1a。Vue/TUI が使う端末 binary の互換基準を、実行できる最小 Rust 成果物へ落とす。
入力は利用者の Rust 移行/autonomous 指示、全体設計 `../20261114-rust-migration/design.md` の W1a、
固定した現行 `packages/protocol/src/frames.ts` と oracle fixture。

## 目的 / ゴール

現行コーデックと同じ bytes/復号結果/エラーを返す Rust library と、その binary を手元で検査できる状態。
server/PTY/状態を起動せず、外部 fixture を実物の CLI へ渡して検証できる状態。

## ユーザーストーリー

- US1: 移植担当者として、wire の差を実装初期に検出したい。なぜなら server 移植後のデバッグを減らせるため。（AC1, AC2）
- US2: 検証担当者として、Node 不要の配布 binary を fixture で検査したい。なぜなら後続の比較の起点にできるため。（AC3, AC4）

## スコープ

対象: INPUT/OUTPUT/SNAPSHOT の library encode/decode、開発用 `sodactl compat frame-inspect`、oracle fixture、build/test/smoke。
対象外: 製品 server/認証/PTY/terminal parser、既存 CLI 全コマンド、GUI、拡張、既存 state 変更、実環境切替、性能目標の達成宣言。
全体 work は継続中。この部分が通っても全体 AC を完了扱いにしない。

## 機能要件

- 現行 binary 形式と不正入力時の挙動を比較できる。
- raw OUTPUT/INPUT を文字列へ強制変換せず保持する。
- snapshot の geometry/UTF-8 と paneId の byte 長を扱い、既存が許す空ID/0 geometry も codec では拒否しない。
- 実物の CLI は file/hex 入力を JSON へ復号し、入力エラーと IO エラーを終了コードで区別する。

## 非機能要件 / 制約

- Rust は固定 version と lockfile。現行 oracle の採取に Node を使うが、Rust CLI 実行に Node を要求しない。
- library は副作用なし。参照元ファイルの hash を確認し、参照repo/プロセスを変更しない。
- decoder の出力は借用を基本にし、raw body を複製しない。
- 性能受入は全体 design の予算に従う。今回の codec 試験を server/TUI/desktop の軽量化達成と扱わない。

## 完了条件 (受け入れ基準)

- [ ] AC1: 現行 TS の出所/hash/実行環境を記録した fixture に対し、3種の encode/decode が bytes/値の両方で一致する。
- [ ] AC2: 短い入力、ID/geometry 欠落、未知型、不正 UTF-8/BOM、255 byte ID 境界、raw 非UTF8、0/u16最大 geometry を観測して一致を検証する。
- [ ] AC3: build した実 CLI に fixture を file/hex で渡して JSON/終了コードを確認でき、Node/server 不要で動作する。ファイル上限とIO失敗も検証する。
- [ ] AC4: fmt/clippy/test/release build と隔離 smoke、独立 review を通し、開発/実行手順と未実装の範囲を記録する。

## 未確定事項 / 調査不足の自己評価

文字列の BOM/不正 UTF-8 の具体例を追加採取する。調査済み source の限定追加観測なので短い research を実施する。
native UI 等の研究は本 work では再実施しない。
