# 調査 — PTYの入力結果と期限

## 調査の問い

- 入力の受理、OSの書込み、保留バイト数、停止はどこで確定するか。
- キューの所有を維持しながら、部分書込みと期限を観測できるか。
- どの境界を実PTYで検証できるか。

## 分かったこと

- `crates/pty/src/linux/mod.rs::Pty::try_write` は閉鎖、上限、キュー容量を検査し、非空の入力を `InputPacket` として送る。呼出元が受け取る成功はキューに入ったときの結果。 [PTYの利用手順](../../../docs/pty.md)
- `crates/pty/src/linux/io.rs::{InputPacket, writer, write_ready}` はパケットを一度取り出す。Rustixから返った正の書込み数をバイト順に加算し、待機できる非同期FDを使う。パケットのDropは完了・取消・停止のどの経路からも保留量を減らす。パケット所持者が結果を集約できる。
- `crates/pty/src/linux/mod.rs::Pty::from_owned` はキュー、停止、writerの所有を作る。`supervisor::run` が停止を通知し、既存の `IoTasks::finish` が期限でwriterをjoinまたはabortする。結果はパケットと同じ世代に限れる。
- `crates/server/src/runtime/panes/owner.rs::Control::Input` は通常入力の承認後にキューの受付結果を返す。今回の対象は、後続の内部処理が利用する別契約。通常のREST/WSと端末プロトコルに変更は不要。
- `crates/pty/src/unsupported.rs` はprocess機能なしと非Linuxのコンパイル入口を提供する。そこでは成功したPTYハンドルを作れない。公開の期限には `std::time::Instant` を使える。
- `crates/pty/src/linux/mod.rs` の実PTY試験でrawモードと非読込み子に対するキュー容量を検証している。新しい実試験は4バイトを読み返し、停止、期限、保留枠を確認できる。追跡期限はPTYカーネルが受け付けたバイトと書込み前の検査から測り、受け側の会話成立や手作業の内容を使わない。

## 設計への申し送り

既存のwriterのみが書込みと進捗を変更する。結果の受取先が消えても、別パケットや別実行への入力を起こさない。期限待ちをキューの別経路に置かず、停止と同じwriterで優先する。入力の期限と子の停止の期限を分ける。
