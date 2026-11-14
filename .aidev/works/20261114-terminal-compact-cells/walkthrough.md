# レビューガイド: compact Cell

## 変更概要 / 目的
32端末の履歴保持PSSが旧Rust約525MiBだったため、論理値を維持して一般cellを24→16byteへ変更した。両幅で約361MiB、旧比0.688。これはfinite engine内部の改善で正式server/TUI予算ではない。

## 重要ポイント
`third_party/alacritty_terminal/src/term/cell/storage.rs`にprivate union/Arc所有を隔離する。lower31 flagsと私的tagを分け、論理bit31はrare dataに保持する。Clone/Dropは物理tagだけを見る。COW中はexclusive borrowのguardがcountを所有し、unwind時もCellへ戻す。NoneとSome(empty)は別値。

`term/cell.rs`のEq/Debug/serdeは5つの論理値だけを見る。GridCellはflagsの値APIへ移り、Termの印字はwhole template clone、cursor restoreは現在のextraだけを保存後に戻す。公開Session/CellRefとwireは維持。

## 所有フロー
```mermaid
flowchart LR
  Cell[Cell owns one Arc count] --> Guard[exclusive Restore guard]
  Guard --> COW[Arc make_mut]
  COW --> Restore[Drop restores pointer or inline colors]
  Restore --> Cell
  Semantic[Eq / serde / view] --> Getter[logical getters only]
```

## 検証 / リスク
通常422tests、production Miri serde3/330rows、ASAN kernel142、3負対照の狙ったruntime失敗とexact復旧、外部13smoke+rich12+paired8を確認。元機能47/92/133×2/50pathは不変。156本の統合計測は失敗0。Ready CPUは起動＋生成/parseの診断。

Miri/ASANは網羅証明ではなく、Linux ABIサイズも他OS保証ではない。finite journal/live/Replica/ANSI/PTY/正式性能/製品結線は後続。詳細はtest-result.md、performance-audit.json、functional-source-audit.jsonと各rawを参照する。
