# 調査 — 固定した作業先のファイル保存

## 問いと確認できた事実

- Q1 遠隔の通常操作が期待する保存は何か。従来の操作は読み取った版を指定し、標準入力のUTF-8を既存ファイルへ保存する。新規作成は別の操作。今回、参照したのは機能の範囲。 [現行稼働版の手順](/workspaces/sodashitsu/docs/remote-work.md:110)
- Q2 既存のRust側で実体と版はどう記録されるか。信頼済み `ReadTicket` はルートのstat、PJ相対位置、ファイルmetadata、内容ハッシュ、更新可否を保持し、通信文書から組み立てられない。固定読取りは元の `ProjectInstance` と実際に開いた安定ハンドルを比較する。現在の読み取り票はこの安定ハンドルを保持しない。 [読み取り票](../../../crates/workspace-files/src/ticket.rs) [固定読み取り](../../../crates/workspace-files/src/fs.rs)
- Q3 書き換え中の失効・結果はどう扱われるか。通常保存は前後の版検査と `PreparedWrite` を使用する。名前・一時ファイル・条件を検査してから、FD相対のrenameを実行し、後処理の失敗と書き換え効果を別に観測する。操作の監視は待機側が切断した後のsettlementを区別できる。 [保存](../../../crates/workspace-files/src/fs/write.rs) [置換](../../../crates/persist/src/atomic.rs) [操作の監視](../../../crates/persist/src/operation.rs)
- Q4 競合の意味は何か。通常Web編集は製品内の保存を直列化し、外部の同権限プロセスについては最終検査を使う。一般的なrenameは外部プロセスのファイル版を条件にしたCASではない。 [通常編集の設計](../20261117-native-workspace-files/design.md)

## 実装アンカー

- `fs.rs` の `read_from_scoped_root` と `with_scoped_root`、`ticket.rs` の `ReadTicket`。読む時に確認した物理ルートを保存へ渡す起点。
- `fs.rs` の `child_directories` と `read_stable_at`、`fs/write.rs` の `save_inner`。同じ親FDから版を照合し、すでにある保存の後処理と監視を共有できる。
- `fs/write/tests.rs` の実置換、直前の競合、許可拒否、後処理失敗の試験。固定保存にも同じ物理効果の確認を適用する。

## 設計への申し送り

Bの実行主体による読み取り票の発行・消費、A/Bの結果照会、通常WebとB間の書き込み所有、本文の転送は後続の通信結線で扱う。今回は信頼済み読み取り票と同じ物理PJを照合できる保存関数を用意する。
