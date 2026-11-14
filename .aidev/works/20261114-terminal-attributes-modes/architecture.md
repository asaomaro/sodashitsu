# 構造: 既定parserとopt-in端末状態の境界

## アーキテクチャ概要
```mermaid
flowchart LR
  B[UTF8 write / finite admission] --> P[owned vte Processor]
  P --> H{SGR optional hook}
  H -->|false| D[original attribute/color dispatch]
  H -->|true| X[xterm attribute update]
  D --> K[owned Term / Cell / Grid]
  X --> K
  P -->|private45 / BS / soft reset| M[opt-in mode handling]
  M --> K
  K --> V[borrowed View / Attributes]
  K --> C[private checkpoint replay]
```
元parserのcolor iteratorを複製しない。CSIのparameter groupだけを任意callbackへ渡し、色引数として消費される値に別のSGR callbackを呼ばない。製品PTY/GUIへの辺は作らない。

## コンポーネント / モジュール
- third_party/vte/src/ansi.rs: Handler.xterm_sgr/default false、xterm_soft_reset/default no-op、xterm_c0_linefeed/default false（C0だけ、falseは旧linefeed）、SGR outer group処理/CSI ! pでの呼出し。他sourceは固定upstreamのまま。
- third_party/alacritty_terminal/src/term/mod.rs: compatの単調enable、private45/BS/soft reset/SGR hook/cursor restore。modeは既存TermMode内のbit、templateとgridの移動は既存経路を利用。
- 同term/cell.rs: Flagsをu32とし新BLINK/OVERLINE/EXPLICIT_SPACEを追加。追加side map/CellExtra allocationなし。
- 同grid/row.rs: xterm_wrapped_from_previousの独立bool。new/from_vec/resetはfalse、clone/行移動/非reflow resizeは保持。Eqに含めserdeはdefault false/skipで既定表現を維持する。互換enable時だけwrapline等がtrueへする。
- crates/terminal/src/lib.rs: newでwidthと新compatを有効化。入力/operation/responseの所有と予算は既存のまま。
- view.rs: blink/overlineの型つき観測、URL由来logical underline、native_flags u32とcanonical wrapped_from_previous getter。元wrapped getterはnative cell marker診断のまま保持する。checkpointは操作列を再生するので、新flags/mode/部分制御列も同じ更新経路で再現する。
- tests: generic default dispatch trace/native default-vs-opt-in、target属性/mode、固定92case×2profile/split/checkpoint、予算/Poisoned/URI output amplification。
- tools/compat/terminal: fixed source/幅/92case oracle/5known query residual、両vendorのsource hash/patch/license、採取script。Nodeは開発比較のみ。

## インターフェース / データモデル
VTE hookは`&[u16] -> bool`を同期で呼び、借用sliceを保持しない。falseなら元dispatch、trueなら処理済み。kernelのenable bool既定falseを公開のenable-only methodでtrueへする。SGR enumの意味を変更せず、既定generic handlerには新しいAttrを出さない。

native Flagsは固定u32、blink/overlineはCursor.template/actual Cell/normal/alt/historyに既存コピーで運ぶ。EXPLICIT_SPACEは印字spaceだけactual Cellへ付ける。Row boolはcellから独立し、前行末のerase/overwriteで失われない。saved cursor復元だけopt-in時にcurrent extended attrsを保ち、pending wrapを解除する。CellRef/Attributesは借用から値を読む。owned projectionの事前costはsize_of<CellData>等の実型サイズから計算するため、型幅変更を予算の計算から漏らさない。

## 処理フロー / シーケンス
1. Sessionの既存admission成功後にProcessorが入力を処理する。拒否時はkernel/hookへ入らない。
2. SGR outer loopでoptional hook。opt-inで0/5/21/25/53/55なら直接flags/既存Attr APIへ、6/他値は元dispatchへ。color値の消費は既存inner iteratorだけで行う。
3. private45はopt-inのときのみmodeを更新。grouped modeのiteratorは既存のままなので他modeも処理する。
4. BSはenabledかつmode45ならpending-wrap/普通の左移動/条件付き前行復帰を選ぶ。current Row boolを検査/解除し、補助的なnative前行末WRAPLINEも解除する。戻った末尾の幅/内容（明示spaceとnullを区別）を使って空のwidth1 cellを一度だけ飛ばす。旧/新cursorと影響する行末をdirtyにする。CSI Dは別の既存経路。
5. Row lifecycleはdesignのEL/ED/reset/DECALN/newline規則で更新。C0 newlineの非scroll移動先を解除し、ESC D/indexは保持する。linefeedは互換時のpending-wrapを解除する。
6. DECSTRはbufferを消去せずattrs/modes/margins/saved cursorをdesignの範囲でreset。RISは既存reset_stateがnew bitsも解除するが、compat enable設定を解除しない。
7. Viewで新属性を読み、checkpoint restoreは元operationsを同じparserへ再投入する。native response replay/drain/capは変えない。

## 設計判断
- 既定false/no-op hookとenable-only kernelで、元のnative意味を維持する。3sourceの固定VTE import/小差分は、二重parserや大量のVT dispatcher再実装より保守単位が小さい。
- 行wrapを前行cell flagへ同一視する旧案は撤回する。rootの実回帰失敗を根拠に独立Row boolへ置き、印字spaceをbitで区別する。論理行数最大18192に加え既存Storage未使用行cache/Vec容量も伴う固定metadataで、mapやworkerを増やさない。
- 新属性をCellExtraへ置かずflagsにする。原典はfg/bg属性をsave/restoreしextendedを保持するため、元の保存規則と一致させやすく、余分なcell heapを増やさない。
- URLのpublic isUnderlineとstyle getterの差は研究で実測した。今回はlogical boolを揃え、描画style/画素全体を保証しない。
- root workspaceは両vendorをexclude、kernelからvteをpath固定。Cargo.lockとhash/patchで監査し、fmtは全workspace member、foreign sourceは独自様式を保持する。

## tasksへの申し送り
fixture/source/provenance→VTE importとdefault trace→kernel flags/独立row wrap/space/reset/restore→facade/比較/smoke/docs→cross/test/finalreview。VTE/kernel/facadeはtaskcheck、fixture/docs/testだけはcross/finalへ。新規製品fileは数十を超えない小〜中規模として進め、tasksで分割判定を明記する。rootが原典照合、別contextは内部レビューだけ。parentT3を閉じず、次のquery/metadata/live/ANSI/PTY等へ継続する。

実装補足D7: Rowの追加fieldに伴いgrid/storage.rsの固定4word unsafe swapをVec::swapへ置換し、任意Row layoutで全metadataが移動することを保証する。
