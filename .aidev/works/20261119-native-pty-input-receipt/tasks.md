# タスク — PTY入力の受領値と期限

- [x] T1: 同じwriterで期限付き入力を処理し、カーネルへの書込み結果を確定する。
  対象: `crates/pty/src/{model,lib,unsupported}.rs` と `crates/pty/src/linux/{mod,io}.rs`。
  依存: なし
  AC: AC1, AC2, AC3
  点検: 同一キュー、所有と順序、期限が来たときの続行、部分書込み、終了、上限と機能なしの公開形。
  検証: 実writerの既存試験、パケットのDropで既知の受領値、入力上限と拒否。
- [x] T2: 隔離PTYと期限を含む試験を整え、利用する側に契約を記す。
  対象: `crates/pty/src/linux/mod.rs` の実PTY、実環境のPTYスモーク、`docs/pty.md`。
  依存: T1
  AC: AC1, AC2, AC3, AC4
  点検: 全体点検で実行時のproducerと組合せを確認する。
  検証: 実raw byteの全入力、待ち行列・非読込みの期限切れと部分入力、通常入力と停止、対象外の静的入口。
- [x] T3: 通知の受取側が消えても、同じキューの入力の順序を保つことを実PTYで検証する。
  対象: `crates/pty/src/linux/mod.rs` の実PTY試験。
  依存: T2
  AC: AC1, AC2, AC3, AC4
  点検: 受取側破棄から後続の通常入力までを全体で再点検する。
  検証: 受領値を捨てる追跡付き入力と通常入力を、実PTYで順に一度だけ読み返す。
