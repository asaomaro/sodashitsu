# 設計: 端末kernelと有限sessionの分離

## アーキテクチャ概要
```mermaid
flowchart LR
  F[固定原典fixture / width profiles] --> C[compat test]
  C --> S[sodashitsu-terminal Session]
  S --> A[owned alacritty kernel]
  W[生成width tables] --> S
  S --> V[borrowed View / CellRef]
  S --> P[immutable Checkpoint]
  P --> R[restore: operations replay + drain]
  R --> S
  A --> E[bounded native response queue]
```
製品server/PTY/TUI/GUIとの辺は存在しない。source Nodeは採取のみ。kernelは依存先でありworkspace memberではない。rootのexcludeにthird_party/alacritty_terminalを入れ、upstream独自tests/PTY codeは製品APIから起動しない。

## コンポーネント / モジュール
- vendor: 23source/ライセンスを固定。src/term/mod.rsの3hookだけ変更、生成patchとhash manifestで監査する。既存upstreamAPIの既定を変えず、新adapterが明示的にopt-inする。
- terminal/lib.rs: Config/Limits/Size/Error/Profile、Session/Checkpoint、View/BufferView/CellRef、native event sink。backend型を公開しない。処理は同期、tokio/worker/Nodeへの依存なし。
- terminal/widths.rs: 2profileの定数runとbinary search。生成元file hashと本数はmanifest/testで照合する。
- tests/compat.rs: 原典observerと同じ名前のprojectionを作る。JSONはdev-dependencyのみ。case+fieldの既知差一覧に対して完全一致比較し、個別の一致/未一致を記録する。
- tools/compat/terminal: oracle/widths/known-differences/source manifest。採取scriptはworkのAST抽出と同じbody、source/output boundaryチェックを保持して移設。rootのみ原典との照合を行う。
- example/smoke: 最小入力→Unicode/wrap/resize/alt/checkpoint/restore/reset→exit0をrelease artifactで実行。

## インターフェース / データモデル
SessionはConfig、現在Size、Term<EventSink>、Processor、Arc<Vec<Operation>>、accepted input bytes/operation count、bounded event sinkを所有する。OperationはWrite(owned UTF8)/Resize(valid Size)のprivate enum。CheckpointはConfig、同Arc列、checkpoint時の未取得native応答copyをprivateに所有、外部から偽造できない。Session::checkpointはPoisoned時Err、他は不変clone。後続の書込みでArc::make_mutし、既存checkpointを変えない。

Viewは&Sessionを借用し、native Termのnormal/alternate gridをmodeに応じて選ぶ。getterはreadonly hookを用い、観測のためにswap_altしない。BufferViewはhistoryからvisibleまでのline iterator、cursor（pending wrap込み）/wrapped/cell属性/URIを公開する。CellRefはbackendへの借用で、文字列/結合文字iterator・幅・色・flags/link等のreadのみ。View::projection()は必要な場合だけ所有diagnostic値を構築し、呼出側（test/example）が原典JSONへ変換する。借用APIにより全grid copyを日常操作の前提としない。

## 処理フロー / シーケンス
new: validate limits/requested dims/history→cols1を2へ正規化→effective visible area/cell upper bound検査 → Term/Processor生成 → width callback選択。write: check poison→empty no-op→bytes/op budget admission→record owned operation→Processor.advance→queue overflow判定。resize: check poison→requested dimensions検証→cols1を2へ正規化→effective visible area/cells検証→effective same-size no-op→operation budget→record→resize_with_reflow(false)。初期及びresizeのcols1は2に正規化する。検査エラーはstateとcheckpoint履歴に影響しない。

native response sinkはPtyWriteのみ、64KiB/1024件を超える前に追加を止めsticky overflowにする。write完了時にPoisonedとして返す。非PtyWrite eventは副作用なし。take_native_responsesはVecを取り出しbyte countを戻すが、overflowはresetまで解除しない。checkpointに保存されるpendingは上限以内。restoreは各opの後にnative再生応答を捨てて累積を防ぎ、最後に保存pendingを置く。resetはinitial Configで作り直して全private stateを置換。

## 設計判断
- checkpointをANSIに見せかけない。固定input列から実parserを再実行することでnative全buffer再現を検証する一方、wire serializerの未成立を残す。
- finite input予算は内層の採用/解析境界だけ。live paneへ直接使わず、無期限sessionの資源制御は後続互換workで実装する。
- native eventからclipboard/GUI等のhost処理を呼ばない。native応答の相違をqueueで観測し、原典応答と称してPTYへ流さない。
- vendorの大量fileは1つの固定import単位。facadeは数fileの小さい層であり、vendorとadapterが共同検証を要するため過剰なsubtask分割を避ける。tasksで最終判定する。

## tasksへの申し送り
fixture/provenance→vendor hooks→bounded Session→borrowed observations/checkpoint→compat matrix→release smoke/docs→crossの順。Sessionの予算/Poisoned、vendor resize/width、checkpoint/restoreにはtaskcheck。fixture/生成table/docs/testのみはcross/final。全てtaskごとlocal commit、remote pushなし。原典wire/metadata/query/images/live/PTYを未完了台帳に戻す。
