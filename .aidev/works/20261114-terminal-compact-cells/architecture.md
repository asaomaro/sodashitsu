# 構造設計: compact Cell

## アーキテクチャ概要
Cellの物理表現とArc所有をprivate storage moduleへ隔離し、semantic Cell API→Grid/Term→facadeを維持する。serdeはsemantic層だけに置き、protocol/parserへ依存方向を逆流させない。

```mermaid
flowchart TB
  VTE[VTE parser: unchanged] --> Term[Term / Grid generic operations]
  Term --> Cell[Cell semantic methods]
  Cell --> Storage[private storage.rs / Arc guard]
  Serde[semantic serde helper] --> Cell
  View[facade CellRef / projection] --> Cell
  Storage --> Arc[immutable RareData / Arc::make_mut]
  Bench[isolated benchmark] --> Session[finite Session]
  Session --> Term
```

## コンポーネント / モジュール
- `term/cell/storage.rs`: Cellのrepr(C)16byte物理型、private union/RareData/guard、Clone/Drop/Default/SendSync、色/flagsのgetterと更新、extraのborrow/更新/置換。全unsafeをここへ置く。新DataのpointerはArc::into_rawのみ。
- `term/cell.rs`: storage::Cellを従来pathへre-export。Flags/CellExtra/Hyperlinkの既存定義、zerowidth/underline/hyperlink/clear_wide/is_empty/reset/line_length、semantic Eq/Debug/serde。型サイズ以外のlogicは元契約。
- `grid/mod.rs`と`resize.rs`: generic GridCellの値flags/set/insert/removeだけを使い、private tag/ColorUnion/Arcを知らない。test usize/charも同じtraitへ更新。
- `term/mod.rs/query.rs/search.rs/selection.rs/vi_mode.rs`: accessorのみ。writerはtemplate cloneを移し、restoreはextra-onlyを保持。query/mode dispatch自体は変更しない。
- `crates/terminal/src/view.rs`: CellRefの公開形を保つ。native_flagsはlogical32bitを使う。既存kernel_compatとgold比較を維持。
- `tools/compat/terminal/cell-*`: 元330caseを固定するfixtureとserde/cloneの独立検証。research generatorは元field APIの証跡として保持する。検証用serde依存を製品常駐featuresへ足さない。
- `tools/perf`/example: Cell変更前のrich対応baselineと新candidateの隔離比較。Node参照は3package entry pinningを維持。計測器の変更は別taskで点検する。

## インターフェース / データモデル
Cellはcだけpublic field。他の物理fieldはstorage module限定。fg/bg/flags getter、set_fg/set_bg/set_flags/insert_flags/remove_flags、既存extra系APIは値で使う。親module向けextra()/with_extra()/replace_extra()/copy_extra_from()はprivateでborrowを返せる範囲を制限する。

GridCellはflags()->Flags/set_flags(Flags)、default insert/remove。semantic serde helperはc/fg/bg/flags/extraだけを扱う。Serialize/DeserializeをStorageへ実装しない。NoneとSome(empty)、unknown flags bit31、現在extraを保つcursor restoreを横断不変条件とする。

## 処理フロー / 所有シーケンス
```mermaid
sequenceDiagram
  participant Caller as semantic mutator
  participant Cell as Cell / private storage
  participant Guard as restore guard
  participant Data as Arc RareData
  Caller->>Cell: mutate extra
  Cell->>Data: promote inline if needed
  Cell->>Guard: exclusive Cell borrow + Arc::from_raw(owned count)
  Guard->>Data: Arc::make_mut (COW if shared)
  Caller->>Data: update extra slot
  Note over Caller,Guard: unwindも同じguard Dropへ
  Guard->>Cell: Arc::into_raw + tag restore / inline demotion
```

Cloneはrareだけrefcount+1、Dropはrareだけ-1。known flags編集はheaderだけ。guardは外へ返さず、ユーザーcallback/iteratorへ保持させない。guard中のCellの旧pointerは触らず、Dropで戻してから通常アクセスへ復帰する。

## 設計判断
16byte native Color unionはpointer provenanceを保ち、12byteのinteger packingとsafe enum24byteの双方を避けられる。lower31 flagsをheaderへ残し、リンク付きspaceなどのknown flag変更でrare Dataを無用にcloneしない。CellExtraをData内へ保ち、二重Arc/二重allocationを増やさない。必要なCOWはArc::make_mutで行い、panic時もRAIIで所有を回復する。

None/Some(empty)の意味はtag有無だけで判定しない。tag1でもextraNoneかつ論理high_flag=trueがあり得る。Eq/serde/public viewは必ずlogical getterを使う。

## tasksへの申し送り
1. 固定serde330/検証器と性能比較の準備を先にcommitし、Cell変更前のrich対応baselineを保持する。
2. storage/Cell/generic trait/全access結線は共同でcompileする不可分task。ただしunsafe自体はprivate小moduleとして独立点検しやすくする。既存functionを削ってcompileを通さない。
3. production ownership/serde/default/replay/rare/thread/panic/負対照/Miri strict/ASANを固めてから、統合PSS/処理コストを比較する。
4. audit/notices/docsと親T3台帳を更新し、crossとfresh最終reviewを通してlocal着地。library成功をlive/PTY/正式性能の完成へ読み替えない。
