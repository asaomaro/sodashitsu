# Rust端末状態コアの段階受入

`sodashitsu-terminal`は有限入力の状態解析・採用試験用libraryです。既存paneを置換していません。実server/TUI/PTYとの接続はまだありません。

```sh
cargo test --locked -p sodashitsu-terminal
./scripts/smoke --terminal
```

`Session::new(Config)`、`write(&str)`、非reflowの`resize`、borrowed `view`、不変`checkpoint`と`Session::restore`、初期状態へ戻す`reset`を提供します。通常/代替bufferのhistory・cell・wrap・cursorを借用観測でき、必要な時だけ`view().projection()`で所有する診断データを作れます。checkpointは入力操作列から実parserを再実行する内部形式であり、ANSI snapshot/保存形式/WebSocketではありません。Nodeはlibrary/smokeの実行に不要です。

| 対象 | 成立範囲 |
|---|---|
| 文字幅 | frozen headlessのUnicode6とTUI Unicode11のscalar幅を固定。全scalarを元providerの採取runと検査。grapheme/画像描画全体の保証ではない |
| 状態処理 | buffer/cursor/属性/link、blink/overline/OSC8論理下線、mode45 reverse-wrap/DECSTR、非reflow resize、入力分割、両bufferと履歴のcheckpoint再生 |
| 端末応答 | native PtyWriteの診断採取のみ。原典互換応答としてPTYに送信禁止 |
| 画像/ファイル/貼付け/clipboard/IME | 未移植。Vueと既存TUIの機能を廃止しない |
| 製品の再接続/保存 | 原典ANSI serializer/metadata/query対応は次工程。今回のcheckpointで代用禁止 |
| PTY/OS | Linux上の単体テストのみ。PTY所有/handoff/ConPTY、Windows/macOS実機は未検証 |

frozen HEADは`176b20258b2082fa92b70abebc07e08e3023caef`。`tools/compat/terminal/oracle.json`は47case/34path caseを採取した原典で、pathは将来metadata移植の比較入力として保存しています。現在path処理をRustへ移植したという意味ではありません。属性/modeの追加45caseを含む`attributes-modes.json`は92caseです。Mirror6/Replica11各92caseについてactive projectionの87caseが一致し、端末問い合わせ応答の5caseは期待する差そのものを固定して検査します。`known-differences.json`は差が増えても減ってもテスト失敗となり、全面互換の合格表ではありません。null cellと明示spaceはこのprojectionで同じ空白へ正規化します。TUI側はwidth初期化だけを比較し、画像filter/描画/応答ownership全体を再現していません。

入力は文字列なので、UTF8 decoderは後続PTY層の責務です。1つのwrite内でも複数writeの間でも制御列を保持します。累計UTF8入力は既定4MiB（最大64MiB）、操作数は既定65536（最大1M）で、使い切れば追加を拒否します。無期限liveに接続する前に別の継続資源制御を実装してください。寸法はrequested各辺1..4096、内部幅>=2、visible面積<=1M、history<=10000。cell上界`cols*(2*rows+history)`は既定2M（指定最大48M）で先に検査します。極端な寸法/historyが既定で拒否される制約を製品設定へ黙って持ち込まないでください。

拒否されたwrite/resizeのadmissionは状態を変更しません。native応答は64KiB/1024件を超えると処理途中の部分反映を伴う`Poisoned`になり、resetまで変更とcheckpointを拒否します。復元中は再生応答を操作ごとに排出し、checkpoint時点で未取得だった応答だけを復元します。GUI/clipboard等のeventは実行しません。owned projectionはcell metadataとcopyするtext/linkの論理payloadを先に数え、8MiBを超えれば`ObservationBudget`を返します。借用観測は可能です。

所有kernelは`third_party/alacritty_terminal`の0.26.0（Apache-2.0、MSRV1.85.0、default feature無効）。初期のwidth callback/inactive readonly getter/non-reflow resizeに加え、明示enableの属性/mode/行wrap互換処理を所有します。VTE0.15.0（Apache-2.0 OR MIT、MSRV1.62.1）も所有し、SGR/DECSTR/C0 linefeedの既定無効hookを追加しています。Cell flagsはu32、Rowは前行からのwrapを独立に保持し、行移動にはlayout依存のunsafeを使いません。`Attributes`はblink/overlineを公開し、URLのあるcellのunderlineは論理値です（描画style/画素一致の保証ではありません）。`BufferView::wrapped_from_previous`がcanonical行情報で、元の`wrapped`はnative末尾cell markerの診断です。source hash/patch/ライセンスを`tools/compat/terminal`とvendor内に保持しています。widthデータ元のMIT noticeも保持しています。依存にPTY関連crateが含まれますが、本libraryからOS処理は呼びません。Rust workspaceは1.100を使用しています。

sizeofやcell/入力予算はRSSの厳密上限・削減率ではありません。合成parser試験で製品全体性能を達成したとは判定しません。親T3は未完了を維持し、次に継続sessionの資源制御、追加ANSI互換、metadata/query、ANSI snapshot/history互換、PTY採用とOS検証を進めます。

整形チェックは`cargo fmt -- --check`でworkspace memberを対象にします。`--all`は固定外部crateまで別規則で再整形するため付けません。外部sourceはhash/patchを別途照合します。

今回のLinux ABIでCell24bytes/Row40bytesを観測しました。追加Row boolはserde false省略/legacy defaultを備えますが、native ABI/serde表現を製品保存形式とは扱いません。既定kernel/native handlerの意味を保つテストとowned patchを更新時に照合してください。
