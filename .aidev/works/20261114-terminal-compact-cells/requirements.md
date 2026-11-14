# 要件: 端末セル保持の省メモリ化

## 背景 / 課題
利用者は軽量なRust製基盤を求め、全taskをaidev/autonomous・local task commit・最後だけpushとしている。親20261114-rust-migration T3/AC5・AC13の採用試験を継続する。前work terminal-engine-memory（a5a0695）で空状態は小さいが履歴5000×32端末ではRust約525MiB/旧Node約417〜424MiBとなった。一般cellの保持表現を改善する。charterなし。

## 目的 / ゴール
多数の履歴付き端末を保持した際のメモリ増加が抑えられ、既存の文字・属性・リンク・保存復元を同じように扱え、live/ANSI/PTYへ進められる状態。

## ユーザーストーリー
- US1: 利用者として、複数エージェントの出力履歴を残してもメモリが過大に増えないでほしい。軽量な常駐基盤を維持したいから。（AC1, AC2）
- US2: 利用者として、色/結合文字/リンク/代替画面などが省メモリ化後も同じように動いてほしい。機能や復元の正しさを失いたくないから。（AC2, AC3）
- US3: 保守者として、内部表現の所有と安全・性能を追跡したい。圧縮や共有で寿命/clone/drop/serde/CPUの問題を持ち込まないため。（AC3, AC4, AC5）

## スコープ
### 対象
- 現owned kernelのCell/稀な属性とそのaccess箇所を調査し、同じ論理値を少ないメモリで保持する。
- native defaultとopt-inの意味、facade read-only view、finite checkpoint、typed metadata/queryを維持する。
- 多数履歴の実PSSと処理コストを旧候補・旧Nodeと比較し、単なるsizeof変更を効果と扱わない。
### 対象外
- live/ANSI wire/Replica role/実PTY/desktop等の追加機能、既存機能や形式の廃止。
- 正式server+TUI/製品性能の完成宣言、稼働中環境の変更、原典repoの変更。

## 機能要件
- F1: 文字/色/全flags/結合文字/underline color/hyperlinkを論理値として保持し、clone/mutation/dropが独立性を保つ。
- F2: default/parser/kernel/query/metadata/resize/両buffer/history/checkpointの既存比較が維持される。元47/92/133caseと50path fixtureは変更しない。
- F3: serdeが有効な場合もpointer/tag等の内部値を出力せず既存のsemantic Cell表現を読み書きする。未知flagsを含む入力の扱いを調査し、安全な値以外をpointerへ解釈しない。
- F4: 境界/所有/異常/実メモリと処理コストを検証し、正式予算とは区別する。

## 非機能要件 / 制約
Node拡張/Python/Vue/既存UI方針は維持。public Session/CellRefの意味とwire/snapshotは変えない。新規実体IDは作らない。原典照合はrootのみ。内部pointer/unsafeを使うなら不変条件を局所化・文書化し、clone/drop/共有/serde/全color/flags/多様な文字で実行検証する。unsafe無し案も研究で比較する。owned source/hash/patch/licenseを更新し、変更が数十fileを超えるなら独立sliceに分ける。

## 完了条件 (受け入れ基準)
- [ ] AC1: 前workと同条件の32履歴端末で候補PSSを旧候補比0.70以下へ減らし、旧Nodeを超える退行を解消する（両幅profile・反復rawで確認）。これは内部の改善目標で親の正式server/TUI予算を代替しない。
- [ ] AC2: 133case×2幅/50pathと元47/92不変、default/opt-inと両buffer/history/resize/checkpoint/予算/query/metadataの振る舞いが維持される。
- [ ] AC3: Cellの意味/clone/COW/drop/結合文字/色/全flags/serdeの契約を検証し、内部状態やpointerを外部値として復元しない。必要なメモリ安全検査を実施する。
- [ ] AC4: 実PSS/RSSと負荷処理コストを旧候補/旧Nodeと比較して効果・悪化の有無・未検証範囲を示し、正式性能を未判定で維持する。
- [ ] AC5: owned監査/重要taskcheck/cross/workspace checks/外部smoke/最終独立review・修正再reviewとtaskごとlocal commitを通過し、親T3を未完了のまま次へ進む。

## 未確定事項 / 調査
Cellの直接field access/GridCell flags参照API/Color表現/unknown flagsのserde、rare属性の共有と寿命、12/16byte等の表現案・unsafe無し案・ツール検査可用性、実CPU影響をresearchで確定する。型サイズから効果を推定して実装方式を決めない。
