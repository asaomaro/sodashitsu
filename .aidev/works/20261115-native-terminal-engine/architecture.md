# 構造: native terminal engine

## 責務 / 境界
research A1–A9とdesignの現行policyが根拠。parser/kernel/facadeの型は相互に結合しているため一時old/new bridgeを置かずatomicに切替する。通常VTと有限所有を持つlibraryのままで、live PTY/GUI/OS操作は呼ばない。

```mermaid
flowchart LR
  S[Session admission / journal] --> P[Native UTF8 VTE parser]
  P --> C[bounded pending OSC / DCS]
  C --> H[standard ANSI Handler]
  H --> T[Native Term state]
  T --> G[Grid / compact Cell16 / safe Row]
  T --> E[native typed Event]
  E --> K[EventSink / current context + dimensions]
  K --> M[immutable typed Metadata]
  K --> R[Owner only bounded responses]
  S --> V[borrowed View / bounded projection]
  G --> V
  M --> V
```

## 有限stringの所有
ParserはOSC bytes/field positions/overflowとpending終端だけを所有し、ANSI ProcessorStateはselected DCS keyだけを所有する。途中writeでもcallerへ借用bufferを返さない。完全なBEL/STでだけ通常callbackを呼び、CAN/SUB/invalid ESCで取消してから次列を処理する。generic cancelはnative parserのcontrol通知であって旧Xterm raw hookのadapterではない。

OSC64KiB/16fieldsとDCS16ASCIIbytesは追加前に検査し、overflow時は本文を増やさず終端まで捨てる。取消/overflowから次の正常列へ回復する。title4KiB/stack32、cwdURI16KiB/rawpath4KiB、Progress範囲はdomainで再検査する。input/operation/cellとresponse64KiB/1024/projection8MiBも別々の既存予算であり、RSS上限とは表示しない。

## Kernel / metadata / query
Native Termはcursor/mode/SGR/scroll/両buffer/historyの唯一の真相。normal WRAPLINEを使いxterm独立Row状態を持たない。Cell16byteのrare Arc/COW/drop/provenanceとRow safe Vec swapは残す。旧propertyをまとめてupstreamへ戻してこの修正を失わない。

Termはtyped Eventだけを送る。metadataはevents.rs/metadata.rsのimmutable値、host設定はcontext.rsのQueryContext。普通のRGB palette/optional real pixels/optional appearanceを使い、invalid文字列→黒や架空metricsを作らない。動的colorはTerm override優先。pixel積はu32。

2031購読はTerm所有のboolだけ。Session.update_contextはTermの現在購読を参照し、Ownerだけのpalette/appearance変更通知を生成する。EventSinkへ購読状態を重複保持せず、RISやDECRQMと二重の真相を作らない。996問い合わせはEventSinkがその時点のhost appearanceを読む。

title/cwd/progressはヒントで、FS/URL/clipboard等を操作しない。invalid updateは最後の正常hintを保持。RISはmetadataとterminal購読をresetしhost context保持、Session.resetは初期contextに戻す別batch。render styleのunderlineとhyperlinkを別データで扱い、core viewでlinkをunderlineへ読み替えない。

## Session / 応答所有 / replay
Sessionは&mut操作を事前admissionし、native parser/state/context/dimensionsとjournalを同じ順序で更新する。同期callbackはprivate EventSink mutex内の有界stateだけを更新し、controller/OSへ再入しない。OwnerはPtyWrite/Color/geometry/appearance/statusの全応答で共通queueを使う。Replicaは応答をqueueへ投入せず、state/metadataは同じ経路で更新する。追加formatterはrole確認後だけ呼ぶ。native kernelが既に作った一時PtyWrite文字列は受口で破棄し、文字列生成そのものがゼロとは主張しない。

checkpointはprivate op journal+初期設定+role+未取得response。restoreはnativeに同じ順序で再生し、opごとの再生responseを捨て、最後に保存した未取得分を戻す。partial control/pending終端を含めて再現する。旧保存形式を読むreaderではない。poisonしたSessionの変更/checkpoint拒否とresetでの回復を保持する。

## Producer / consumer同時更新
T1はVTE lib/ansi/xterm_params削除→Term/event/query削除/Row/Cell flags→terminal context/events/metadata/lib/view→全current tests/examplesを同時更新する。新context/metadataは恒久modelで旧public型への変換なし。既存normal session/role/width試験を更新し、旧kernel/parser/query oracle専用をnative正負へ置換。probeの現行schema2は変えない。

T2はproduction14入口とcurrent資料/親進捗/owned notice。T3はtest/review/deliver。未使用包括artifact/hashpatch整理は次leafに分け、親T3はまだ未完了。

## 検証で守る経路
- cancel/overflow/partial completeと次列回復、UTF8 C1非再処理、native Params/SGR/mode/cursor/両buffer/history/reflow、Cell16byte/Row所有。
- current色/実geometry/明暗/metadataとscopeではなくroleの所有、context/resize/RIS/reset/checkpoint、response/observation予算。
- 初回失敗もraw保持。pixelのu16乗算だけ戻す負対照は他build/testと並行せず、exact bytes/hashを復元して正対照。
- root一次source照合、重要T1 taskcheck/cross/fresh final、allconsumer static/current release端末/実probe/committed外部14smoke。旧oracleや製品全体の完了へ読み替えない。
