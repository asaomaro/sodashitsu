# レビューガイド: finite query/metadata

## 変更概要 / 目的
既存の有限端末stateへquery応答とtitle/progress/cwdを結線する。原典の133case×2文字幅/50pathの範囲を固定し、live pane、Replica role、ANSI snapshot、全OS/正式性能は親T3に残す。

## 重要ポイント
- VTEは唯一の制御parser。new_xtermだけraw OSC/選択DCS/u32 main32+sub32を保持し、既定constructor/default callbackを維持する。
- kernelは借用eventとfixed snapshotのみ提供する。facadeだけがtheme/appearance/pathを処理し、全応答が同じ有界queueへ入る。
- context/notifyも操作journalへ入る。restoreは各操作の応答を排出してからcheckpoint時のpendingだけを戻す。RISと新batch resetは別契約。
- tests/compat.rsはgold比較後にlive/split/restoredへ直接追加query/appearance変更し、投影だけで見えない状態差も確かめる。

## 処理フロー
```mermaid
flowchart LR
  Input[UTF8 input / C1 normalization] --> Parser[VTE opt-in parser]
  Parser --> Kernel[kernel modes / borrowed query snapshot]
  Kernel --> Facade[query context / metadata]
  Facade --> Queue[one bounded response queue]
  Journal[immutable operation journal] --> Restore[replay / drain per operation]
  Restore --> Pending[restore pending replies only]
```

## 主要な変更箇所
- third_party/vte/src/xterm_params.rs: fixed parser parameters。
- third_party/alacritty_terminal/src/term/query.rs: mode/query lifecycle。
- crates/terminal/src/query.rs: query handler/context。
- crates/terminal/src/metadata.rs: typed metadata/path helpers。
- crates/terminal/src/lib.rs: activation/C1/journal/restore。

## リスク / 限界
有限入力/操作/応答の論理予算はRSS保証ではない。url単体MSRVとlock graphを区別する。実PTYの応答ownerは未結線で、finite Sessionをそのまま常駐paneへ接続しない。次の工程で実メモリ比較を先に行う。
