# 調査 · Linux TUIの拡張形式のキー入力

- 固定TypeScript `176b2025` の `packages/tui/src/input/decode.ts::keyFromCode` は拡張形式のコードポイントを生成し、Ctrl・Alt・Shiftを分ける。 `packages/tui/src/input/encode.ts::legacyBytes` と `ctrlByte` は内側アプリ向けの通常の列へ変換する。文字のShift、AltのESC前置、Ctrlの文字・数字・記号と、変換できないCtrlを落とす動作は同ファイルの試験にもある。
- Rustの `crates/tui/src/input.rs::sequence` はCSIの境界と端末レポートを識別する。 `Decoder::drain` は途中のキー、有効化前のバイト、ブラケットペーストを分離してから `route_key` を呼ぶ。その時点で拡張キーの文字を正規化できる。 `Action::encode` は既に内側アプリのカーソルとキーパッドのモードを反映する。
- Rustの `crates/tui/src/interactive.rs::Interactive::route` は同じ `Decoder` の結果から通常の入力・画像貼り付け・ローカル切替を区別する。単一ペインの `crates/tui/src/view.rs` と複数ペインの `crates/tui/src/view/tab.rs` は入力の準備、タイムアウト、runへの束縛をこの部品で扱う。
- 隔離X11で実XTerm 390の `modifyOtherKeys=2` を使い、同梱man記載の `formatOtherKeys=0` と `1` を一つずつ動かした。実打鍵のCtrl+A、Alt+X、Shift+A、Ctrl+/、Ctrl+B、Ctrl+Vは、両形式でそれぞれ別のエスケープ列となり、Shift+Tabはどちらも同じ `CSI Z` だった。エミュレーターの実出力を隔離PTYの生バイトとして照合した。

## 設計への申し送り

同じ字やバイトに正規化される追加修飾が、ローカルの切替や貼り付けを呼ばないために、入力の送信形式とローカル操作の条件をともに保つ。端末レポートと範囲外の拡張形式は既存のCSI境界でまとめて破棄する。受信側の実装なので外側の拡張モードの切替は要求しない。

名前空間内ではXTerm自身にPTYを作らせるとttyグループを設定できない場合がある。同梱manの `-S/dev/pts/N/FD` を使い、既存の隔離Xvfbで試験側が開いたPTY masterを渡した。実X11のウィンドウIDと物理Ctrl+Aが同じslaveへ届き、 `CSI 97;5u` を観測した。この経路は試験ホストの端末設定を変更しない。

設定済みの実XTermを現行のRust版につなぎ、物理的なCtrl+Aが外側では `CSI 97;5u` として、選択ペインの実PTYでも同じ拡張列として現れることを再現した。期待値は1バイトの `01`。
