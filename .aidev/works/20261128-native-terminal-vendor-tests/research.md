# 調査 · 有界な端末入力とタイトル履歴の単体検証

## 調査の問い

- OSC の既存6件は、承認済みの終端・入力上限のどこから外れたか。タイトル履歴の件数・順序・リセットは何を検証できるか。
- 製品構成を含む VTE の3構成と kernel の単体試験を、現行ソースと固定依存でどこから実行できるか。

## 判明した事実

**F1 終端と容量。** 現行契約は OSC 最大16フィールド、`std` 64 KiB、`no_std` 指定容量。BEL または完全な `ESC` `0x5c` のときだけ完了し、超過・CAN・SUB・不正な `ESC` で破棄して復帰する。`advance_osc_string` はメッセージ内の `>= 0x20` を `;` と UTF-8 継続バイトも含めて1バイトずつ数える。OSC 開始列、終端、無視される C0 は計数外。`;` はフィールドを区切り、終端時に最後のフィールドが確定するため、15セミコロンが16フィールド、16セミコロンが17フィールド。`change_state` は pending の `ESC` に `0x5c` が続いたときに完了して Ground に戻り、独立の ESC callback を発生させない。続けて別のエスケープ命令が始まる場合は保留中の OSC を取り消してその命令に進む。`末` の UTF-8 `e6 9c ab` の `0x9c` は継続バイトとして他の本文バイトとともに渡る。 [承認済み設計](../20261115-native-terminal-engine/design.md#parser--controlの完了所有) [製品ドキュメント18行](../../../docs/terminal-core.md#rust端末状態コア) [VTE `change_state` 179行、`advance_osc_string` 446行、`action_osc_put_param` 569行、`osc_end` 604行](../../../third_party/vte/src/lib.rs)

**F2 失敗入力と契約の照合。** 表の「契約上の観測」は F1 を根拠に算出したもの。実測値は前作業の `vte-core.log` に記録され、ANSI と Kitty 前の `7e5c96cc` の no_std 両構成でも同じ。`std`/ANSI の同試験バイナリは前作業の採取範囲外。 [前作業の検証記録と生ログの所在](../20261128-native-kitty-cli-images/test-result.md#追加で観測した失敗) [既存の試験](../../../third_party/vte/src/lib.rs)

| 試験と位置（`third_party/vte/src/lib.rs`） | 旧入力・期待 | 契約上の観測 |
| --- | --- | --- |
| `parse_osc_max_params` 1024行 | CSI の `params::MAX_PARAMS`（32）に由来する33個の `;`。末尾は単独の `ESC`。空16フィールドの OSC 1件を期待 | 上限超過かつ終端未完了で0件。16フィールドの正常完了と17フィールドの完全終端後の破棄を別々に観測できる。 |
| `exceed_max_buffer_size` 1108行 | `52;s` ＋1124バイトで本文1128バイト。`no_std` で切り詰めた1件を期待 | `no_std` 既定1,024バイトでは0件。`std` では64 KiB 内なのでこの入力は正常な1件となる。`std` の上限検査には64 KiBをまたぐ入力が必要。 |
| `exceed_fixed_osc_buffer_size` 1422行 | `Parser<32>` に `52;` ＋132バイトで本文135バイト。切り詰めた1件を期待 | `;` を含め32バイトが境界。本文135バイトの完全終端は0件で、その後の正常な OSC を処理できる。 |
| `osc_c0_st_terminated` 1058行 | ASCII 本文、完全な ST。callback 2件を期待 | 完全な ST で非BELの OSC 1件。単独 `ESC` まででは0件。 |
| `osc_containing_string_terminator` 1091行 | `2;末` と完全な ST。callback 2件を期待 | UTF-8 3バイトをそのまま持つ非BELの OSC 1件。本文の `0x9c` では完了しない。 |
| `fixed_size_osc_containing_string_terminator` 1456行 | `Parser<5>` に分割した `2;s末` と完全な ST。callback 2件を期待 | `2`・`;`・`s`・UTF-8 3バイトで本文6バイト。容量5では0件、容量6では完全な ST 後に非BELの OSC 1件を観測できる。 |

**F3 タイトル履歴。** 承認済みの上限は32件。`Term::push_title` は上限に達したら index 0 を取り除き、現在のタイトルと制御文字の印を末尾に積む。`pop_title` は末尾から復元する。`window_title` は設定・push・pop・reset をすでに検査するが、上限部分は同じタイトルを4,097回積んで4,096件と比較するため、除去された項目の順序は検査できない。前作業の150件中1失敗はこの比較で、Kitty 前との実装・試験の一致は静的照合の結果。調べた7件は試験が現行契約に追従していないことで説明できる。 [承認済み設計](../20261115-native-terminal-engine/design.md#native-kernel-state--cell) [kernel 定数47行、`push_title` 2427行、`pop_title` 2441行、`window_title` 3439行](../../../third_party/alacritty_terminal/src/term/mod.rs) [前作業の検証記録](../20261128-native-kitty-cli-images/test-result.md#t1-実装後の局所検証)

## 影響範囲と実現性

- **F4 構成。** root workspace は vendor 2 crate を `exclude` に指定し、製品の `sodashitsu-terminal` は kernel を `default-features = false` で参照する。kernel 側が VTE の `std,ansi` を有効化する。VTE 単体は VTE 自体を `std,ansi`、機能なし、`ansi` の3構成で個別に選べる。kernel と一緒に選ぶと VTE に `std` が入るため、`no_std` 2構成は VTE を個別に実行する。kernel 単体の全範囲には kernel default の `serde` を使う `grid_serde` と `logical_serde_excludes_stamp_and_deserialization_gets_a_new_identity` が含まれる。 [root manifest 1–4行](../../../Cargo.toml) [製品 manifest 11行](../../../crates/terminal/Cargo.toml) [VTE features 44行](../../../third_party/vte/Cargo.toml) [kernel features 34行と VTE 依存88行](../../../third_party/alacritty_terminal/Cargo.toml) [kernel grid_serde](../../../third_party/alacritty_terminal/src/term/mod.rs) [kernel row serde](../../../third_party/alacritty_terminal/src/grid/row.rs)
- **F5 既存実績。** 前作業は隔離 workspace の両 vendor manifest の `[lib].path` を実ソースに向け、VTE no_std 2構成と kernel default の単体試験を `--release --locked --offline --lib`・既存 root target で実行した。比較した scratch lock の全68件の `name/version/source/checksum` は root lock の集合に含まれる。ローカル crate の依存辺は dev/feature 構成で異なる。`--lib` は `parselog` 例や kernel の `ref` 結合試験を範囲から除く。前作業で使った `.git/...` の固定絶対パスはその checkout 用。 [前作業の検証記録とロック証跡](../20261128-native-kitty-cli-images/test-result.md#t1-実装後の局所検証) [VTE example 定義](../../../third_party/vte/Cargo.toml) [kernel integration 定義](../../../third_party/alacritty_terminal/Cargo.toml)
- **F6 入口。** リポジトリの `scripts/smoke` はルートに移動し、Cargo と `CARGO_TARGET_DIR` を解決する。既存 `--terminal` は `terminal_smoke` と `live_pty_smoke` の入口。vendor 単体を全構成で起動する入口は見つからなかった。 [既存の入口と `--terminal` 分岐](../../../scripts/smoke) [端末の検証手順](../../../docs/terminal-core.md)

## 実装アンカーと注意

- **A1** OSC 試験は F2 の6関数。`Dispatcher` 914–945行は OSC と ESC の callback を別々に記録する。CAN/SUB は Execute callback 自体を出し得るので、取消後は OSC の不在と次の正常入力を観測する。既存 `native_parser` は完全 ST・取消・超過後の復帰を製品側 `Processor` で検査している。 [VTE test dispatcher](../../../third_party/vte/src/lib.rs) [製品の parser 試験](../../../crates/terminal/tests/native_parser.rs)
- **A2** タイトルは F3 の `window_title`。設定・pop・reset の既存観測を残し、上限と順序は識別できるタイトルで検査できる。 [kernel の単体試験](../../../third_party/alacritty_terminal/src/term/mod.rs)
- **A3** 通常入口は F6 の `scripts/smoke` と `docs/terminal-core.md` が候補。継続利用時は外部 worktree でも動くパス、固定依存の変更を検知する仕組み、共有 release target、Cargo の順次実行、失敗の終了コード伝播が必要。vendor ディレクトリ内に生成 manifest・lock・target を作る必要はなかった。 [リポジトリ規約](../../../AGENTS.md) [前作業の検証記録](../20261128-native-kitty-cli-images/test-result.md)

## design への申し送り

- 現行仕様と試験入力に基づき試験修正を検討できる。正の境界と超過の対で、同じ parser が後続入力を扱えることまで確認する。`0x9c` の外部仕様一般への解釈は、この作業では扱っていない。
- 恒久入口での4構成の実行と外部 worktree での動作は未実測。調査中は既存ログとソースを確認し、試験を再実行していない。
