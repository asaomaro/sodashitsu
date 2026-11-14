# 構造: queryの借用イベントと有限state

## アーキテクチャ概要
```mermaid
flowchart LR
  I[UTF8 write / finite admission] --> U[C1 codepoint canonicalization]
  U --> P[owned VTE single parser]
  P --> R[opt-in raw controls / XtermParams]
  R --> K[Term / QuerySnapshot / native mutation]
  K --> E[borrowed MirrorEvent]
  E --> S[EventSink private Mutex state]
  S --> Q[bounded compatible responses]
  S --> M[Arc metadata snapshot]
  C[fixed QueryContext] --> S
  J[immutable operation journal] --> I
  J --> C
```
原典VT framingを外側へ二重実装しない。C1正規化はUnicode制御文字から7bit表現への変換だけで、状態機械はVTEのまま。

## コンポーネント / 責務
- VTE xterm_params.rs: main32/sub32/2^31-1/empty-subの固定長蓄積。std opt-in constructorだけが状態を生成し、元Params/u16/new/非stdの意味を変えない。
- VTE lib.rs/ansi.rs: raw OSC delimiterと終了成功、選択DCSのbody、query CSI/ESC hook。byte断片は入力の一部として保持し、hookの借用を外へ逃がさない。native default fallbackを残す。
- kernel term/query.rs: fixed QueryState/Snapshot（mouse protocol/encoding、cursor/convertEol option、sync、cursor/margins/dimensions/mode）。term/mod.rsが既存Handler操作との順序を所有。protectedはCell flagでcursor/save/restore/resetの既存コピーを利用する。
- kernel event.rs: `MirrorEvent<'a>`とEventListenerのdefault no-op同期method。raw CSI/OSC/DCS/2031/resetとfixed snapshotだけ渡し、palette/URL/FS/GUIをkernelへ依存させない。
- facade query.rs: QueryContext/Palette/HexColor/Appearance/CwdPlatformと応答生成。値で提供されるpaletteはquery時のcurrent contextを読む。raw snapshotからqueryを解決し、nativeとの二重応答を防ぐ。
- facade metadata.rs: Arc<str>のimmutable Metadata、sanitize/strict percent decode/OSC7・9/windows absolute lexical normalize。url2.5.8を使い、pathを調べるためのFS/DNS処理は呼ばない。
- facade lib.rs: EventSink State/ResponsesとOperation、Session constructors/context/notify/metadata/take_responsesと旧alias、checkpoint replay/drain/reset。viewは従来のborrowed cell/row観測を維持。

## 所有 / 同期境界
Sessionだけがparser/Termを変更する。EventSinkはclone可能Arc<Mutex<State>>で、callback中の短いlock一つでcontext/metadata/lastAppearance/queueを更新する。callbackはTerm/Sessionへ再入しない。QuerySnapshotは値、payload/paramsはcallback中の借用だけ。

Metadataはprivate Arc<str>のfieldを持つ値をcloneして返し、MutexGuardをcallerへ渡さない。contextは固定長。journalのcontext variantにはBox/Arcを使い、Write enumを巨大化させない。checkpointは初期contextとimmutable journal/未取得queueを保持、各op再生後queueを排出し最後に未取得分を戻す。meta/2031/option等は同じparse/mutation経路で再構築する。

## lifecycle / 処理順
1. healthy/input/operation admission→元のop記録→C1変換→single parser。
2. raw hookが認識したqueryはconsumeしsnapshotイベントだけ送る。未知をnativeへ委譲するか、原典無応答として消費するかはquery表で明記する。h/lは保持したmain32を適用し、2031を見ても他modeを落とさない。
3. ?996nのappearanceを先にappendし、続いて先頭Ps CPR。OSC4は各valid indexを順にqueueへappendし全出力をまとめて無制限Vecに作らない。
4. metadata/update_context/notifyも同じprivate stateへ。overflowは既存Poisonedとして扱い、callbackエラーをPTYへ出さない。
5. Input RISは2031無効、ANSI state/mouse/protected/syncリセット、metadata/context/cursorBlink/convertEol optionを保持。DECSTRはANSI state/protected/syncをresetするが2031/metadata/context/mouse protocol/encoding/cursorBlink/convertEol optionは保持する。これらの差はresearch追加実測とquery-option-lifecycle/query-mouse-transitionsが根拠。
6. Session.resetは新batchとして元context/寸法と空metadataへ戻る。復元はop記録順を再実行し通知/返答を重複送信しない。

## 資源 / 異常境界
既存64KiB/1024 responseとPoisoned、4MiB input/65536ops/cell/projection境界を維持。raw/controlは有限入力に束縛される。選択DCSはUTF16 payload上限超過後保持を止め、中断時は処理しない。OSCもhandlerのpayload上限を確認する。title push/popを原典無効として消費し4096 title cloneの増幅を防ぐ。値の上界をRSS保証とは呼ばない。field更新はArcを置換してsnapshotを不変に保つ。admission拒否時にはmetadata/context/queue/journalを変えない。

## 設計判断 / 変更の単位
u16から情報が落ちた後に推測して返す案は採らない。default parser/kernelを保ち、新constructors+listenerを明示結線する。Windows normalizeは絶対drive/UNCだけを受けるsource helperの範囲に限定したlex処理で、host OSのPath解釈へ依存させない。

T1固定入力/監査→T2parser/std-default traces→T3kernel snapshot/lifecycle→T4facade/query/path→T5matrix/checkpoint/smoke/docs→T6全体検証。T2–T5はparser/state/安全/公開APIなのでtaskcheck、T1/docsと最終検証のみはcross/final。元の47/92を保ち133case/path50比較、重要修正はfix-only負対照。全workspaceと外部13smoke、別context最終review。必要ならVTEのstd無しansiも隔離した最小依存projectでcheckし、元のcfg境界を確認する。数十fileの新独自codeにならない固定module単位で進める。原典検証はrootのみ。
