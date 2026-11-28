# テスト結果 · 端末vendor単体検証

## 実行したもの

既存release target・固定依存・CARGO_NET_OFFLINE=true、1名のCargo担当で順次実行した。

| コマンド・構成 | passed | failed | ignored | filtered |
|---|---:|---:|---:|---:|
| `./scripts/smoke --terminal-vendor` VTE std/ANSI | 55 | 0 | 0 | 0 |
| 同 VTE no_std core | 35 | 0 | 0 | 0 |
| 同 VTE no_std/ANSI | 57 | 0 | 0 | 0 |
| 同 kernel default/serde | 150 | 0 | 0 | 0 |
| terminal `native_engine` / `native_parser` | 7 + 4 | 0 | 0 | 0 |
| terminal lib `live::tests::inline_png_` | 3 | 0 | 0 | 13 |
| terminal lib `live::tests::kitty_` | 7 | 0 | 0 | 9 |

vendor4構成は計297回の試験実行で、同名試験を構成ごとに含む。試験名の重複を除くvendor単体は208件（VTE58、kernel150）。既存の関連端末21件と、実入口の偽Cargo7ケースを確認した。全workspaceやserver/Webの一括合格を意味しない。

偽Cargoではlock不一致=exit1/起動0、Cargo非ゼロ=exit37/起動1、ignored・集計欠落・重複・不正形式=exit1/起動1、正常=exit0/起動4を確認した。`cargo fmt -- --check`と`git diff --check`はいずれもexit0。

## 受け入れ基準ごとの判定

- AC1: pass — 既存OSC6試験で16/17フィールド、構成別容量ちょうど/超過、BEL/ST、分割UTF-8、取消と同一parserの復帰を検査した。通常入口で全構成を実行。
- AC2: pass — window_titleで32/33件、最古除去、新しい32件の逆順popと既存の設定/reset/Noneを確認。
- AC3: 単体・異常系pass、外部起動は後述 — 固定lockと実vendor sourceで4構成を絞り込みなしに実行。既存6関数/タイトル試験の削除・skipなし。
- AC4: pass — native_engine/native_parserの既存11件、inline PNG3件、Kitty7件。単体の明示filter外は本ACの合格数へ含めていない。

## 失敗の証跡

coding内の偽Cargoによる入口確認で、fixture identity不一致でも既存の共通buildが先行した。実Cargoは未起動。以下は実出力で、identity mismatchの拒否そのものは正しく、起動回数が誤っていた。

```text
identity: exit=1, calls=1, expected=1/0
terminal-vendor: fixture lock identities absent from root lock: [('adler2', '999.999.999', 'registry+https://github.com/rust-lang/crates.io-index', '320119579fcad9c21884f5c4861d16174d0e06250625266f50fe6898340abefa')]
```

修正: `scripts/smoke`の`--terminal-vendor`を最初のcaseへ移し、共通build前に終了させた。修正前の観測はscratchのfake-check/identityログに保存。以前からのOSC6/タイトル1の失敗は前作業の生ログを参照し、この作業の新しい退行とは区別する。

## 起動確認（smoke）

コミット後の外部worktreeから通常入口を実行して記録する。

## 未検証の穴（skip / 環境不足）

本作業はvendor library単体の4構成と既存の関連端末試験を対象とする。vendor example/integrationや全server/Web・全OSの合格は主張しない。

## 証跡の範囲

前作業の失敗ログ、今回の実入口・各関連試験・終了コード・tool返却はscratch `vendor-terminal-tests/` に保持し、配布用の証跡を本workのevidenceへ収録する。初期のfake検証には対象versionの選択ミスがあり、その初回ログは上書きされ、JSON保存helperの例外で最初のtool返却も失われた。この欠落を補完したとは扱わない。実不具合を検出したround1と修正後のfake/実試験のログは保存済み。製品ロジックの修正は無いため、production rollback buildによる負対照は対象外。
