# 仕様: 端末応答の所有役割

## 概要
finite Sessionのquery stateへimmutable ResponseRoleを渡す。Ownerは従来互換、Replicaは状態解析を続けながら応答生成/保持を抑止する。幅profileと独立。

## 設計方針
新enumとconstructorでopt-inし、Configのpublic fieldを増やさない。takeで捨てる方式はoverflowが先に起きるため採らない。private query Stateにroleを保持し、native EventSinkも同じroleを読む。役割を途中変更しない。既存のkernel→EventSink→query Stateという責務/依存の向きは変えない。

## 対象範囲
crates/terminal/src/{lib.rs,query.rs}、tests/response_role.rs（新）、examples/terminal_smoke.rs、docs/terminal-core.md、docs/migration/progress.md、親tasksT3。元fixture/kernel/Node/Vue/Pythonは無変更。

## 依拠する既存の事実
research F1–F6/research-sources.jsonを参照。lib.rs Session/Checkpointはfinite replay、EventSinkはnative PtyWriteとMirrorEventの2経路、query.rs State::{event,osc,dcs,notify}がcompat応答を生成する。Mirror.ts:118/272–295のサーバ応答とPaneTerminal.ts:53–56/72–133の非転送をrootで確認済み。Config public literalの互換維持と元fixture133×2が前提。

## インターフェース / データ構造
- `#[derive(Debug,Clone,Copy,PartialEq,Eq,Default)] pub enum ResponseRole { #[default] Owner, Replica }`。widthは変えない。
- 既存`Session::new(config)`/`new_with_context(config,context)`はOwnerへ委譲。
- `Session::new_with_role(config,role)`、`new_with_context_and_role(config,context,role)`を追加する。`response_role(&self)->ResponseRole`を提供。
- private Stateにrole、Checkpointにroleを格納する。Sessionのroleはevents内のStateから取得し二重管理しない。EventSink::defaultはOwner。

## 振る舞いの詳細
Ownerのquery/notify/native入口は従来どおり。Replicaでは次を行う。
1. EventSink::send_eventのPtyWriteはqueueへ入れない（将来native fallbackが増えても境界を保つ）。nativeカーネルが文字列を生成する場合は受口で廃棄する。
2. query State::eventのCsi/Dcsは返答生成前に抑止。Mode2031/Resetは既存追跡を維持する。OSCは0/2/7/9のmetadataを従来どおり処理し、4/10/11/12は返答format/loop前に抑止する。
3. would_notifyはOwnerだけtrueになり、Replicaのnotifyは応答もoperation journal追加も発生させない。context変更/Mode2031追跡は保持するが、last reported appearanceの値は実際に応答するOwnerの内部責務でありrole間一致対象外。
4. take_responsesとdeprecated aliasは常に空、overflow無し。既存input/operation/cell/projection予算は維持する。
5. checkpointはroleを保持しrestoreは同roleで再生成、resetも元role/context/configへ戻す。checkpointのprivate形式をwire/永続形式へ読み替えない。

同じ幅/入力/op列では両bufferのcells/attrs/links/wrap/cursorとmode、metadata、dimensionsがOwnerとReplicaで一致する。応答自体と応答生成の内部追跡/notify journal件数は意図的に異なる。表示の完全互換や原典TUIの画像/描画差の保証ではない。

## ドメイン固有の考慮
サーバだけがPTY応答を所有するという既存境界のlibrary準備。Replica11だけでは応答抑止にならないので呼出側は明示roleが必要。実TUI/PTY結線は別work。finite journalと累計上限は引き続き存在し、liveへ接続しない。

## エラー処理 / 異常系
Role自体は2値で不正入力無し。Config/finite予算は従来のadmissionとsticky Poisoned規則。Replicaでも予算超過を成功扱いしない。Ownerのqueue overflowも従来のまま。

## 受け入れ基準との対応
- AC1: 元tools/compat/terminalの47/92/133/50pathをbytes不変で既存testsを実行。旧constructorと明示Owner、width6/11の正負応答を検査する。
- AC2: 元133caseのopを両role/両widthへ与え、上記native観測を比較し、Replica応答空を各opで確認。query bomb（COUNT1024超、BYTES64KiB超）/OSC色/DCS/2031/native EventSink直接eventを追加検査し、Ownerの応答が実際に出るpositiveも保持する。
- AC3: 既存query入力を途中で分割しcheckpoint/restore/context/resize/reset、role保持と空応答・finite input/operation/cell budgetsを検証。抑止やrestore/reset役割だけを外す負対照で狙ったruntime assertionを失敗させ、exact bytes復旧/positive再実行。
- AC4: 重要taskcheck/cross、workspace fmt/clippy/allfeatures/default/releaseと通常tests、committed外部13smokeで新roleのrelease経路も起動、fresh最終review/local commit。新UI/CLI入口無し、既存terminal smokeへroleを含める。親T3を未完了のまま更新する。
