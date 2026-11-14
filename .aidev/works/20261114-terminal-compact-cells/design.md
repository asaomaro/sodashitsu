# 仕様: 16byte Cellと稀な属性の共有

## 概要 / 依拠する事実
research F1–F9（source hash/research-sources.json、元serde330case、kernel132tests、16byte prototype/Miri strict5tests、storage-only32個498.44→334.53MiB）を入力とする。safe enumでは24byteのまま、12byte案は追加packingとexposed provenanceが必要なため、native Colorを保つ16byte unionを採る。統合PSSはまだ未測定で、AC1は実装後に判定する。

## データ構造 / 所有
private module `term/cell/storage.rs`がCell定義とunsafeを所有し、cell.rsからCellをre-exportする。`#[repr(C)] Cell { pub c:char, flags_tag:u32, attributes:Union }`、Unionは`[Color;2]`または`*const RareData`。現在のColor4/union8、Cell16。pointerの整数化・bit分割・transmuteはしない。

flags_tagの下位31bitは常に論理flags。bit31はprivate rare tagであり、元論理bit31はRareData.high_flagに分ける。known flagsを編集してもshared payloadを複製しない。RareDataはfg/bg、high_flag、Option<CellExtra>を持ちArcで共有する。CellExtra自体のmarks/underline_color/hyperlinkとNone/Some(empty)の区別を保つ。

### 不変条件
1. tag0: Union.inlineに有効なnative Color2個、全logical flagsは下位31bit。heap無し。
2. tag1: Union.rareはArc::into_raw由来の有効allocationで、Cell1個につきstrong count1を所有。全raw flagsはheader下位31bitとhigh_flagを合成する。
3. Cloneはtag1だけincrement、Dropはtag1だけdecrement。CellはCopy不可、UnionのCopyはprivate実装だけ。タグ判定にlogical flags getterを使わない。
4. 変更はexclusive Cell borrow→Arc::from_rawでその1countをguardへ移す→Arc::make_mut→guard DropでArc::into_rawをCellへ戻す。guard中に一時的に旧pointerがCellへ残っても安全なAPIからCellへアクセスできない。unwind時も戻し、guard Dropでallocation/ユーザーcallbackをしない。
5. extraNoneかつhigh_flag=falseになればcolorsをinlineへ戻してArcを解放する。Some(empty)は自動でNoneへ畳まない。private state以外からraw pointer/tagを作らない。
6. shared payloadはimmutable。Send/SyncはRareData:Send+Syncの具体boundを置いて手動実装し、Cell以外のfield追加で安全条件が崩れればcompileで検知する。

## logical API / 互換
cはpublic charを維持。Cellにfg()/bg()/flags()/set_fg/set_bg/set_flags/insert_flags/remove_flagsを用意する。flags()は全u32を保持するFlagsを返す。private extra() borrow/with_extra/replace_extra/copy_extra_fromで親moduleが既存mutatorを実装する。値が同じ色/flags、extraNoneのclearなどはno-opにし不要なCOWを避ける。

GridCell traitはflags()->Flags、set_flags(Flags)、default insert/removeへ変更し、flags_mutの可変参照を廃止する。generic resizeとtest usize/charを更新する。owned fork内部APIのfieldアクセスだけを変更し、public Session/CellRef/Attributes/Config/Error・wire/UIは変更しない。

term::write_at_cursorはtemplate全体をcloneしてc/EXPLICIT_SPACEを調整し、既存wide/spacer cleanup後にcursor cellへ移す。元のfg/bg/flags/extraの結果と同一。restore_cursorはcurrent templateを保持しsaved cursorを戻した後にextraだけをcopy_extra_fromで戻す。savedのc/fg/bg/full flagsを保持し、currentのmarks/underline/linkのOption値を使う。同じfg/bg/high_flagならpayloadを共有でき、異なる場合はextraの意味だけをコピーする。

is_empty/line_length/default/reset/discriminant/foreground/background/zero-width/hyperlink/underlineの規則は元のまま。hyperlink ID生成も変更しない。Rowのwrap metadata/size/安全swapも維持する。

## serde / Eq / Debug
物理StorageへSerialize/Deserializeをderiveしない。cell.rsで元の5field（c,fg,bg,flags,extra）と同じ順・型のsemantic helperでSerialize/Deserializeし、330caseの元JSONと一致させる。extraはOption<&CellExtra>/Option<CellExtra>としてArcの参照先と同じ内容を扱う。logical unknown bit31も通常のflagsとしてdecodeし、必要なら新Arcを割り当てる。raw tag/pointerの入力fieldは元serdeと同じunknown-field規則で無視され、pointerには使わない。Eq/Debugもlogical値だけを使い、None/Some(empty)の差を維持する。

## 変更範囲 / 段階
新storage module/Cell親module、GridCell/generic resize/test、term/query/search/selection/vi_mode、facade view/kernel_compat、330semantic fixture/standalone check、audit/notices/docs/perf。VTE/parser/queryの制御仕様は変更しない。複数moduleの所有境界とunsafeがあるためarchitectureを挟む。20前後の実装/検証file見込みで通常tasks内の段階commitにし、さらに広がる場合は再分割する。

## 性能比較
前workの保持済み旧candidateと新candidateへ同じ入力を与えて32履歴PSSの比≤0.70を判定する。旧Node比較は同じfrozen package3個をpinned loaderで再生成して行う。原典133/92/47/50pathは変更しない。

benchmarkに任意のrich診断条件を追加する。132×43/5000、6000行を1write、各行はRGB SGR、固定IDのOSC8 link、結合文字e+0301と漢字を含み、最後はSGR0/link close/CRLF。論理先頭行は`é漢字 LINK`（入力末尾にspaceを置かず、未出力blankだけを除く）、history5000、cursor(0,42)。普通のempty/history defaultは変えず、追加flagでrichも測定する。入力byte/hashとReady観測を新旧同じにする。

Cell変更前にrich対応のbaseline candidateをbuildし、source/依存/成果物hash付きで保持する。測定器はReadyまでのwall timeと明示childの/proc/stat CPU ticksを追加記録する。これは起動＋生成/parseの診断で、正式load CPUではない。旧新Rustを交互に反復し、ASCII/rare条件のPSS/RSSと処理コストを比較する。Node natural/GC後は従来どおり分ける。性能tool変更も重要taskcheckと実smokeを行い、現状の72trial旧rawは改訂しない。

## 検証 / AC対応
- AC1: 同条件1/9/32×幅6/11の反復raw、旧候補・旧Node・新候補の比較。sizeofは補助だけ。
- AC2: 元133×2/50path/47・92不変、workspace/default/native kernel132以上、resize/両buffer/restore/query/予算の既存tests。facade API維持。
- AC3: semantic330gold、全color/32flags、clone/COW/NoneSome/多量marks/共有URI/unknownhighbit、Arc解放/SendSync/thread/panic guard、malformed/unknown serde入力。production storageのMiri strictとAddressSanitizerを実行する（一次条件はresearch F7、ASANはRust Unstable Book sanitizerの公式手順）。fix-only回帰負対照をruntime失敗で確認してexact bytes復旧。
- AC4: ASCIIとrichのPSS/Ready wall/CPU ticks、元nativeと比較した値と未検証範囲を明記。正式server/TUI/製品CPU/遅延/全OSの合否は未判定。
- AC5: owned全hash/patch/license、新fileは/dev/null差分。重要taskchecks/cross、workspace fmt（--all無し）/clippy/test/default/release、standalone kernel --lib全features/serdegold、外部13smokeと拡張benchmark smoke、最終別context reviewと修正再review。taskごとlocal commit、途中push無し、親T3未完了で次live/ANSI/PTYへ継続。
