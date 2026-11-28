# 仕様 · 有界な端末入力とタイトル履歴の単体検証

## 概要と設計方針

OSC の既存6件と `window_title` の入力・期待を、承認済みの終端・資源契約に沿って更新する。境界の両側、同じ parser の復帰、タイトルの順序を観測する。隔離した Cargo workspace から checkout 内の vendor 実ソースを読み、4構成の単体試験を再実行できるようにする。 [要件](requirements.md) [調査](research.md)

## 対象範囲と依拠する既存の事実

- `third_party/vte/src/lib.rs` の `tests` にある6件と `third_party/alacritty_terminal/src/term/mod.rs::tests::window_title`。調査 F1–F3 の OSC 16フィールド・構成別容量・単一 ST 完了とタイトル履歴32件を試験の基準とする。調べた7失敗は試験の追従で説明できるため、パーサーと kernel の製品実装は編集対象外とする。 [調査 F1–F3](research.md#判明した事実)
- `scripts/smoke` に既存の Cargo/target 解決を使う分岐を追加し、`scripts/smoke_terminal_vendor.py` に隔離 workspace と一括実行を置く。`docs/terminal-core.md` の Rust 端末検証手順へ入口を記載する。root workspace では vendor 2 crate を `exclude` に指定している。製品 kernel が使う VTE は `std,ansi`。前作業は no_std 2構成と kernel default の単体試験を実ソースで実行した。 [調査 F4–F6](research.md#影響範囲と実現性)

## 単体試験の観測

| 試験 | 入力と観測 |
| --- | --- |
| `parse_osc_max_params` | `CSI` の定数との結合を解く。識別可能なフィールドを15個の区切りで16個にして完全終端で順序と値を確認する。区切りを一つ増やした17個の列は完全終端でも OSC が発生せず、続く正常な OSC を1件処理する。 |
| `exceed_max_buffer_size` | `52;` から始まる ASCII 本文を `no_std` 既定1,024バイトまたは `std` 65,536バイトにそろえる。境界は本文値を欠損なく1件 dispatch。本文を1バイト増やして終端すると0件で、その後の正常な OSC は処理できる。 |
| `exceed_fixed_osc_buffer_size` | `Parser<32>`、`52;` を含め32バイトと33バイトを比べる。容量ちょうどで本文一致、1バイト超過で0件、以後復帰する。 |
| `osc_c0_st_terminated` | ASCII 本文の後で `ESC` と `0x5c` を分割。前半は OSC 0件、後半の累計は非BELの OSC 1件かつ独立 ESC 0件。CAN・SUB・`ESC [` が中断する入力では取消対象の OSC を観測せず、その後の正常な OSC を確認する。 |
| `osc_containing_string_terminator` | `2;末` の `e6 9c ab` を分割して入力し、ST 完成前に OSC が発生しないこと、完成後に元の UTF-8 本文で非BELの OSC が1件だけ生じることを確認する。 |
| `fixed_size_osc_containing_string_terminator` | 固定容量5と6で同じ分割入力 `2;s末` を使う。`;` を含め6バイトのため、前者は完全 ST でも0件、後者は非BELの OSC 1件で本文が一致する。 |

フィールド数と容量の3件では、境界ちょうど・超過・復帰の各入力を BEL と完全な ST の両方で終端して検査する。成功時の callback は各1件で、BEL 終端では `bell_terminated = true`、ST では `false`。超過時はどちらも OSC 0件とする。

タイトルは設定・通常の push/pop・初期化の既存検査を残す。独立した契約値32を基準に識別可能なタイトルを32件積み、33件目を積んでも32件と確認する。末尾から pop して新しい32件が逆順に復元され、最古が復元されないことを検査する。入力と期待の根拠は調査 F1–F3。 [既存6件の照合](research.md#判明した事実)

## 検証入口とデータ

`./scripts/smoke --terminal-vendor` を通常入口とする。既存の Cargo 探索（PATH、次に `$HOME/.cargo/bin/cargo`）と既存 release target 解決を用い、その Cargo パスと target を Python 3.11 以上の実行スクリプトへ渡す。`CARGO_TARGET_DIR` の既存指定を使え、未指定は checkout の `target`。以前の別作業の `.git` 配下は参照せず、実行ごとに一時ディレクトリを作る。そこに resolver 3 の workspace と、現在の vendor manifest を元にした2つの manifest を置く。`[lib].path` は checkout の `src/lib.rs` を絶対パスで指し、kernel の `../vte` は同じ隔離 workspace の VTE manifest に解決する。登録済み example/integration は隔離 manifest から除く。vendor ソース、通常 manifest と lock を直接読んで検証し、試験対象のソースを複製しない。 [調査 F4–F6](research.md#影響範囲と実現性)

依存は前作業で照合済みの小さい workspace lock を `fixtures/terminal-vendor/Cargo.lock` に固定する。実行時に root lock と fixture lock の `[[package]]` の `(name, version, source, checksum)` を照合し、fixture の全件が root にある場合のみ隔離 workspace にコピーする。解決や更新のための Cargo コマンドは実行しない。`--locked` により manifest と lock が合わない場合は Cargo が失敗する。利用者の通常環境では固定パッケージを取得でき、依存がキャッシュ済みの検証環境では `CARGO_NET_OFFLINE=true` で動作を確かめられる。ドキュメントに前作業の lock の由来を記す。依存変更で root と一致しなくなった場合は隔離 workspace で lock を手動再生成し、root の identity と照合して4構成を実行してから fixture を更新する。

各実行の共通引数は `cargo test --manifest-path <隔離 Cargo.toml> --release --locked --lib`。次の4構成を順番に単独実行する。絞り込みは付けず `-- --include-ignored` で単体試験をすべて実行する。各構成名を出し、Cargo の出力を表示しながら単体試験の `test result:` 集計行を確認する。Cargo が0を返した構成では、成功集計が1行あり、`passed` が正数で `failed`、`ignored`、`measured`、`filtered out` がいずれも0の場合だけ成功とする。ログから各構成の件数・終了コードを記録する。

| 構成 | 共通引数に加える Cargo 引数 |
| --- | --- |
| VTE std/ANSI | `-p vte --no-default-features --features std,ansi` |
| VTE no_std core | `-p vte --no-default-features` |
| VTE no_std/ANSI | `-p vte --no-default-features --features ansi` |
| kernel 全単体 | `-p alacritty_terminal`（既定の serde を含む） |

## 異常系と検証手順

- lock の不一致・読めない manifest・一時領域の作成失敗は Cargo 起動前に診断して非ゼロで終了する。Cargo または試験が失敗した場合は後続構成の起動を打ち切り、失敗した構成とその非ゼロ終了を呼び出し元へ伝える。集計の欠落・重複・読めない形式や件数条件の違反も、構成名を診断して非ゼロで打ち切る。一時領域は成功・失敗のどちらでも片付ける。
- 通常入口の実際の実行に加え、隔離コピーで fixture lock の identity を変更して Cargo 起動前に失敗すること、PATH 上の試験用 Cargo から既知の非ゼロ、終了0かつ `ignored` が正数の集計、終了0かつ集計なしを順に与え、実入口が後続を起動せず失敗することを検査する。Cargo の既知の非ゼロはその値を保つ。外部 worktree では `CARGO_TARGET_DIR=/workspaces/sodashiitsu-rust/target` を明示して同じ入口を検証し、既存 release target を共有する。一つの担当が Cargo 実行を順に所有する。
- ソースと入口を凍結し、主担当の静的点検後に単体群を一括コンパイル・実行する。修正前の7失敗の既存生ログと修正後の生ログを記録する。製品不具合の修正差分が無いため、修正の取り消しを伴う製品回帰の負対照は適用対象外。別 worktree から起動確認を行い、既存 release target を共有する。 [リポジトリ規約](../../../AGENTS.md) [前作業の生ログの所在](../20261128-native-kitty-cli-images/test-result.md)

## 受け入れ基準との対応

- AC1: 「単体試験の観測」の OSC 6件を既存関数名のまま実行する。入力は既存の ASCII/`末`/`s末` と調査 F1–F2 の16フィールド、容量、終端、取り消しを基にした境界列。
- AC2: `window_title` に32件を超える識別可能なタイトルを入力し、設定・順序・除去・初期化を観測する。契約値と既存入力の出所は調査 F3。
- AC3: 「検証入口とデータ」の4構成で全単体を実行し、失敗・skip が各0件。入力は現行 vendor ソース・manifest、root lock と固定した試験 workspace lock。「異常系」の lock・Cargo 終了・集計の失敗と外部 worktree も確認する。
- AC4: `sodashitsu-terminal` の `native_parser` と `native_engine` の既存結合試験、および `live` モジュールの既存 `inline_png_` と `kitty_` 単体を実行する。UTF-8・VT の入力は結合試験の既存列、OSC 1337 と Kitty は `live` 内の分割・拒否・復帰を含む既存画像入力を使う。 [native_parser](../../../crates/terminal/tests/native_parser.rs) [native_engine](../../../crates/terminal/tests/native_engine.rs) [live 試験](../../../crates/terminal/src/live.rs)

## architecture の要否

製品モジュールの境界とデータ構造はそのまま。試験入口は単一の隔離 workspace 生成と順次4実行で、中間サービスや新しい共有パターンは要らない。入出力は既存 manifest/lock と終了コードで完結し、検証対象とファイルを tasks に直接割り当てられるため、architecture 工程を挟まない。
