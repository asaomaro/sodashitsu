# 仕様: 現在の拡張登録editor

## 概要 / 設計方針
current backendへ直接つながる独立Vue dialogを追加する。readによる保存先/文書→単一Entryの生JSON編集→固定した対象・version・入力を確認→新規operation UUIDを一度だけ送信→既知IDの結果という流れ。既存の拡張管理・承認を緩めない。native dialog/APGと既存focus patternsを採用（research F5/UI規範）。backend/persist/権限は変更しない。

## 対象範囲
`web/src/registrations.ts`（新current型/validators/生入力組立）、`extensions.ts` canonical Entry validatorのexportのみ、`client.ts`3API、`components/RegistrationEditor.vue`、`App.vue`入口/全blocking、style、unit/browserと明示spec設定、docs/extensions-registration.md、smoke timeout/外部検証artifact。見込12–16product files、1leaf・分割不要。表示/API/観測所有を跨るためarchitecture実施。

## 依拠する既存の事実
- read8field/edit/result10field、bounded Descriptor、current errors/size/grant、source versionとdigest区別: research F1/F2/A7、server registration/http/journal一次code。
- canonical Entry検証とstrict旧Control、parseJSONのbyte/depth/JSON.parse制約: research F3、extensions.ts registration/operationRecord、protocol.ts:149。
- clientのHTTP12秒/epoch/real connection、取消とoutcome_unknown: research F4/client.ts:121,406。
- Appのauth時unmount、blocking/focus/close guard: research F5/A4、App.vue:97,105,113,182,189,209。
- 実fixture/asset照合/明示2spec/40browser2.9分、config240秒: research F7/A6/A8。

## 型 / validator / API
### read
`RegistrationTarget = {scope:'user'} | {scope:'project',workspace_id:UUID}`。exact keys/nonnil canonical UUID。`sameTarget`は明示値比較、server返却targetと要求targetが一致すること。
`RegistrationSource`はexact `target/root/path/status/exists/version/document/problem`。user root=null、project rootは4096bytes以内の非空文字列、pathは16384bytes以内で表示専用。status readyならexists bool/version hex64/document exact schema_version1/extensions最大16・ID一意・合計JSON64KiB・current canonical9field、problem=null。canonical Entryは既存registration validatorのexportを利用し、project cwd=nullも検査。他3statusはexists/version/document=null、problemはstatus対応のconfiguration_invalid/unreadable/unsafe。最大read128KiB。

### 入力と送信
`RegistrationEdit = {kind:'add'|'replace';id:string;raw:string} | {kind:'remove';id:string}`。rawは最大64KiB、protocol.parseJSONでsyntax/UTF8/有界深さを検査し、root object/idの現在文法1–64ASCIIだけ事前確認。その他のcurrent field/unknown/depth8/nodes4096/default膨張/合計/scopeはbackendが正典。Replaceは選んだimmutable idとparsed idの一致必須。
`registrationBody(operation,target,version,edit)`はouter metadataをJSON.stringifyで安全にencodeし、entry部分だけexact rawを埋め込む。rawをJSON.parse後の値へ置換しない。重複key/1e400/escapeはserver native parserへそのまま届き拒否される。Removeにentry/rawを載せない。最終body128KiBを検査する。出力をeval/HTMLとして扱わない。

### record
`RegistrationRecord`はexact旧envelope10fieldだが新namespace独立validator。change exact kind registration_add/replace/remove・target・id・may_stop_run。kindとmay_stop_run、target/id→生成key一致を検査。digest=source version64hex。status/write_id/changed/error/effect/cleanupの整合は現在journal（research A7）に一致。固定errorはjournalの既存code群にconfiguration_invalid/unreadable/unsafe/changed/entry_exists/entry_missing/unavailableを含む。旧Control operationRecord/change/errorは変更しない。
client `registrationSource(target,cancelled?)`、`registrationOperation(id,cancelled?)`、`editRegistration(id,target,version,edit)`を追加。readはreadOnly/mutable epoch検査、operationはID一致。editはready/現在WS connectionをcaptureし一度POST、response16KiB/epochとintent（operation id/key/version/change）の全値照合。異常reply/epoch変更は結果不明、再送しない。read最大128KiB/result16KiB。既存httpを使う。

## editorの表示 / 操作
独立`RegistrationEditor`はApp auth v-else内で常時mountedし、`open/phase/client/workspaces`を受ける。workspacesは現在Documentのid/label/cwd、任意pathをtargetにしない。ヘッダー「拡張の登録」button、既存「拡張機能」はそのまま。二つの管理dialogと通常modalは同時に開かず、統一したmanagementOpenで入力/resize/splitter/新操作をblockする。
1. 開く: h2へfocus。初回はuserを選びread。次回は同targetを再読取。明示close/Escapeでは未送信draft/source/confirmationを破棄し、入力欄にも「閉じると未保存の入力を破棄、送信済み結果は保持」と表示する。
2. 範囲: userまたは現在workspaceをselectで選ぶ。選択変更は未送信draft/confirmationを破棄する明示操作。loading中の古いreadをcancel/generationで捨て、新targetをread。未送信draftがあるときの再読取buttonは「入力を破棄して読み直す」とし、明示操作でdraftを捨ててからreadする。古いdraftに新versionを自動で結び付けない。選択先のcwd変更/消失、または再接続へphaseが変わった場合はsource/confirmationを無効にし、draftをコピー可能なまま残して警告する。保存は不可とし、入力破棄後の明示readから再開する。消失時は自動で別workspaceへ保存しない。
3. 一覧: root/path/exists・登録一覧と診断を表示。「登録を読み直す」は実行設定のreloadではなくread。invalid等では保存不可・修復なし。missingは空一覧。16件なら追加不可。選んだ登録の「編集」「削除」、追加は「Rustの登録を追加」「Node.jsの登録を追加」。
4. 入力: textareaにcurrent Entry全9field/全nested fieldsを表示し、ユーザーがその全JSONを編集する。追加の入力例はid=new-extension、絶対pathのplaceholder、args空、enabled=false、その他current defaultsを明示。未完成で実行させないための入力例でありbackend defaultを変えない。入力ラベルと64KiB・省略項目はcurrent defaultになる説明、userだけcwdの注意を付ける。Replaceのid変更は拒否。Enterは改行、submit用formのimplicit確定を使わない。
5. 確認: source（target/root/path/version）と編集kind/id/rawをcloneして固定。Removeは元の完全Entryも表示する。新user有効登録は実行対象、projectの新内容は別途承認、Replace/Removeで一時停止し得ることを表示。rawは文字としてpreへそのまま出し、JSON再生成による正規化をしない。取消buttonにfocus。確認中のdraft/target/source変更は確認を無効にする。全ての確定buttonはtype=button。
6. 確定: fresh UUID生成、単一Observedを設定し一度だけclient mutation。pending/未確定の間は他mutationをblock。受理後は確認画面を離れ、sourceを無効化して古いsourceから続けて保存できなくする。保存結果を別regionで保持し、成功/no-op/各失敗/unknown/effect/cleanup/operationIDを表示。完全Entryや資格情報をconsole/URL/storageへ出さない。
7. 結果後: terminalまたは明示的な不明結果の了承後「現在の登録を読み直す」でreadし、新しいversion/現在内容から次の操作へ。再編集で同じmutationを再送しない。project承認は既存「拡張機能」から別操作で行う案内。

## 読取 / 送信 / 結果の所有
- source/draft/confirmationとObservedを分ける。最大source64KiB+draft64KiB+confirmation64KiB+1record16KiB（bounded JS状態。実PSS保証ではない）。opには確認したtarget/root/path/version/id/kind/UUIDを保持し、全Entryをjournalのように積み上げない。
- componentのgenerationとcancel promiseでsource/operationのreadを止め、遅いreplyはopen/phase/generation/target/ID一致時だけ適用。一度に1 read、結果pollは2秒、1 Observedにつき自動照会は累計30回まで（close/reopen/reconnectで回数をresetしない）。30回後は診断と既知IDを保持して自動観測を止め、明示「結果を再確認」1回読取だけを可能にする。close/reconnecting/unmountでstop。hidden中はpollしない。
- mutationはread cancelと別。closeはpending promiseやIDを消さず、同sessionの再open/reconnect後に既知IDだけ照会できる。送信待ち中は新readで404と断定せず、HTTP promiseがsettledしてから結果照会する（HTTP12秒）。
- 送信replyが正常recordなら保持。通信/epoch/不正replyは送信診断を残してknownID観測へ。明らかなHTTP4xx拒否は受理recordが無い可能性を明示して新確認に戻れるが自動再送なし。read側error/404も自動観測を止め、明示「結果を再確認」を出す。手動照会は1回だけで、自動観測の予算を再開/resetしない。結果消失は未実行の証拠ではない。
- terminalを取得したらpoll停止。sourceの自動周期取得はしない。結果不明を明示了承して先へ進む場合も現在sourceのreadを必須にする。最大1つのObservedを明示的に捨ててから次意図。実処理の取消APIは作らない。
- auth_required/unmountでは全private source/draft/confirmation/Observedを破棄し、遅いmutationのfinallyでも復活させない。component disposed/世代ではなくoperation参照一致も確認する。serverのaccepted所有は独立して続く。

## focus / keyboard / 狭い画面
native showModal、h2 tabindex=-1、dialog本体へtabindexなし。Tab/Shift+Tab循環、Escape/明示close→入口へ。stage変更→見出し/textarea、確認→取消、確認取消→元の編集操作、一覧へ戻る→元ID（消失ならh2）。read完了・poll・遅いmutationでfocusを勝手に動かさず、消えたbuttonだけがfocus元だった場合にh2へ救済。focusの遅延処理はgeneration/open/disposed/当該要素を検査。queued closeは!dialog.openの場合だけopen stateを閉じる。
Appのterminal inputとPaneView/PaneLayout blockingを管理dialog全体へ統一し、既存survivor guardやremote focus ownershipを保つ。dialog max-widthとheight、overflow:auto、pre/textarea wrap/scrollで390pxでも全操作へ到達。危険なHTMLをv-htmlへ渡さない。

## エラー処理 / 異常系
HTTPのinvalid_input/scope/limitは入力修正、conflict/configuration_changed/entry_exists/missingは現在文書をreadして新確認。ready以外のsourceに保存しない。read409/503も明示更新で再確認し、無制限retryなし。結果pollのnetwork/404/invalid応答は診断・既知ID・手動照会を保持。effect noneはrunの一時停止なしという意味ではない。session失効はprivate UIを削除。workspace selector変更は別targetの意図として扱い、保持中accepted結果を別targetへ置換しない。

## 検証 / 起動確認
T1でモデル/client unitと既存frontend全体（現在108）・typecheck。T2で実browser（新spec）CRUD/Rust/Node/project承認/競合/不正/close/response loss/reconnect/focus/390px/端末入力非漏洩。T3で不足browser/文書・既存全回帰。重要T1/T2 taskcheck、全cross/fresh final。修正があれば保護1点の負対照・actual rebuild・source bytes/SHA復元・正対照。
新specを--webへ恒久追加。40件2.9分の実績に新規約12〜16件を加えるため、smokeTimeoutSecを420秒へ変更する（poll待機/個別testは30秒/retry0のまま）。外部committed worktreeの独立targetでweb build→全18smokeを一度、途中taskでは対象specだけ。source/実資格情報は不変更。正式性能/他OS/残T7は未完了。

## 受け入れ基準との対応
- AC1: strict source/明示selector/read/診断と実read無副作用。
- AC2: exact current Entry/raw送信、実Rust/Node CRUD/順序/restart。
- AC3: immutable intent/完全確認、raw保存とnative validation。
- AC4: source version/target失効/入力保持と別承認、実競合/既存管理回帰。
- AC5: 単一Observed/既知ID/有限poll/不明とeffect/cleanup、close/reconnect。
- AC6: strict newnamespace/client照合、epoch/realWS、session clear/generation。
- AC7: native dialog/全blocking/focus/390pxと実keyboard。
- AC8: static/unit/browser/外部全18/fresh final/docs、親残scope。
- AC-I1: 同dialog stagesとcloseの所有分離。
- AC-I2: 確認clone/取消無送信とno replay。
- AC-I3: native buttonとtextarea、実keyboard操作。
- AC-I4: focus起点/generation/消失救済/遅いreply非奪取。
- AC-I5: managementOpen一貫blocking/geometry/既存回帰。
