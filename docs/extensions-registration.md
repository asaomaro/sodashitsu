# native拡張登録model

`registration` featureは、Node製JS拡張とnative Rust拡張の登録内容を表す恒久的coreです。旧config/approval/launchへの変換・alias・委譲は含みません。`store`/`controller`はこのnative型を直接利用し、default resolverがexecutionからNative/JavaScriptを選びます。Linuxの隔離試験で実際のRust製・Node製拡張を起動確認しています。

```json
{
  "schema_version": 1,
  "extensions": [
    {
      "id": "demo",
      "execution": {"kind": "native", "program": "/absolute/demo", "args": []},
      "allow": ["agent-start"],
      "main_view": {"title": "主画面", "display": "main"},
      "views": [{"id": "info", "title": "情報", "placements": ["right"], "terminal": "markdown"}]
    }
  ]
}
```

Documentはschema_version整数1/extensions必須、最大16件です。Entryはid/execution必須。idは小文字か数字で始まるASCII小文字・数字・`_`・`-`の1〜64文字、一意です。旧command/tabView/onUnresponsive等の別名、unknown field、重複JSON key、孤立surrogate、非有限数、BOMを拒否します。

executionは`kind:native`のprogram/args、または`kind:javascript`のscript/args/nodeです。Nodeのnodeは省略可能。program/script/node/cwdは実行先OSの標準Pathで絶対パス、最大4096bytes、制御文字なし。実在・所有・権限はここで確認せず、後続のIO/起動が担います。argsは最大64件、各8192bytes・合計32768bytes、NULを拒否します。空白・改行・`$(...)`等は文字列として保持し、shellへ展開しません。

通常defaultはdescription:null、enabled:true、allow:[]、main_view:null、views:[]、on_unresponsive:pass、cwd:null、args:[]。cwdはuser scopeだけで指定でき、projectで指定すると拒否します。allowはscript-html/agent-start/desktop-agentで重複不可、canonical出力では名称順。on_unresponsiveはpass/block。説明は最大200 Unicode文字/800bytes、制御文字を拒否し、空文字は保持します。

管理対象の配布物にはoptionalな`package`があります。形状は`{storage_version:1,install_id:UUID,digest:64桁lowercase SHA256,registration_digest:64桁lowercase SHA256}`です。install_idはnil以外のcanonical lowercase UUIDです。通常の未管理登録はpackageを省略し、Noneのcanonical出力も省略します。これは現在仕様の通常機能で、旧形式のreaderではありません。未知field/版・不正値を拒否します。packageのnullも入力ではNoneになりますが、画面へ渡すcanonical形状は省略です。

registration_digestはpackageを除きenabled=falseに正規化した現在Entry JSONのhashで、実行先/args/権限/表示/cwd等との対応を確認します。scope/rootと実行承認は別に検査します。有効flagだけの変更でもcanonical byte上限を再検証し、上限超過のEntryを返しません。hashは署名や承認ではありません。単独hostの既定resolverはmanaged起動を拒否し、実検証を提供するtrusted adapterが必要です。Vueの現在編集はこの参照を省略せず往復します。[配布物の導入と一覧](extension-packages.md)も参照してください。

package以外でnullを受理するのはOption項目のdescription/main_view/cwd、javascript.node、主画面のmobile_display/terminal_display、追加viewのterminalです。これらの欠落/nullはNoneとなり、canonical出力はnullです。それ以外のdefault項目は欠落だけでdefaultを適用し、明示nullを拒否します。

main_viewは主画面用のtitle/display必須、mobile_display/terminal_display optional、requires_project:false。display識別子はASCII大小英数字・`_`・`-`の1〜32文字です。追加viewsは最大16件でid/title/placements必須。titleは1〜80 Unicode文字/320bytesで制御文字なし。view idはentryと同文法で一意です。

placementsはright/left/top/bottom/float/band-top/band-bottomの非空・重複なし。targetsはtab/pane、非空・重複なしでdefault両方。assistant/requires_projectはdefaultfalse。terminalはtext/markdown/htmlのoptional文字列enumです。旧`terminal:{format:...}`は読みません。view配列と配置・対象の宣言順は保持します。

入力・canonical出力は64KiB、depth8/node4096です。標準JSONはValue生成前に制限し、typed shapeと全fieldの検証後、defaultによるcanonical出力の膨張も検査します。Entry/Documentはprivate値を保持し、変更できる参照やDeserializeを公開しません。Entry::from_valueも全検証を通り、getterで取った値を変更して内部へ戻す経路はありません。Debugと固定enumエラーに本文・path・argvを出しません。Scopeは読み取り時の文脈として保持し、JSONのfieldにはしません。

```sh
./scripts/smoke --registration
```

この入口はproduction registration featureだけのメモリ内検証です。実ファイルの読込と承認は`./scripts/smoke --config`、実子の起動・要求/応答・停止は`./scripts/smoke --controller`、実行環境とargvは`./scripts/smoke --launch`で確認します。

設定成功は承認や実行許可ではありません。旧config/approval/raw_jsonのexport/feature/未使用sourceとimplicit command起動、拡張専用oracle/generatorは削除済みです。端末互換profile/旧toolsも削除済みです。設定編集HTTPとVueの登録編集に対応しています。package/services・他OS/正式性能は後続です。

## 現在文書の編集（Rust保存API）

`store::edit::ConfigEditStore` は、現在形式の文書に一つのEntryを追加・置換・削除します。`ConfigLocation` は信頼したRust呼出し側がuserのprivate state directoryかprojectのcanonical rootから作り、任意の外部入力pathを直接渡すためのAPIではありません。画面からは下記の登録editor、HTTPからは現在APIを使います。

`inspect(location)` は既存の有界IO poolで文書・exists・opaque `SourceVersion` を読み、ファイル・ディレクトリ・ロックを作りません。設定がない場合は現在の空文書を返します。不正な現在形式、読込不能、安全条件を満たさない場所は固定のエラーとなり、推測して空文書に置き換えません。versionはEntryの実行承認digestとは別の値です。

`edit(location, version, RegistrationEdit)` に確認済みのversionを渡します。Addは重複ID、ReplaceとRemoveは不在IDを拒否し、IDの変更はAdd/Removeで明示します。他のEntryと配列順を保持し、全体16件・64KiBと各Entryの通常制限を適用します。全く同じReplaceは元のbytes・inode・modeを変えません。最後のEntryを削除すると、ファイルを消さずに現在形式の空文書を保存します。

versionはscope・実OS path bytes・root/parentのidentityとuid/mode・ファイルの有無・identity/uid/mode/長さ/時刻/raw bytesから作ります。ディレクトリの長さや時刻は、自分のlock/tempで変わるため含めません。同じversionで別々のStoreが同時に保存しても、同じ協調ロックと保存直前の再検査で片方が競合します。競合時は読み直して内容を確認し、新しい意図として保存してください。

projectの`.soda`がなければ、保存時だけpinned root直下に0700で初期化します。作成したFD/identityを保持し、先に別の作成者が置いたdirectoryを自分のものと扱いません。後続の保存に失敗した場合、新しい空`.soda`が残ることはあります。新規・変更保存する設定ファイルは0600です。既存modeは勝手に修復せず、同じ内容の保存では0644等も維持します。編集するroot/`.soda`/fileはサーバと同じ持ち主でgroup/other書込不可を要求し、projectの上位祖先は既存読取と同じowner/world-write/sticky条件を確認します。

`WriteOperation` の取消・保留・実完了・file effect・cleanup情報を保持します。確定段階に入った保存は、呼出し元の取消を保存成功や取消成功と取り違えず、実IO完了まで所有します。missing fileはOSのno-replaceで別の新規ファイルを上書きしません。現在、この新規公開はLinux GNU backendで対応し、非対応backendは明示エラーです。既存ファイルについて、同じOSユーザーの非協調な操作まで原子的に封鎖するCASやfsync durabilityは保証しません。

保存APIは承認・無効状態をまとめて書き換えず、拡張を起動しません。projectの新しい内容に対する実行承認は別に必要です。`./scripts/smoke --config` は隔離した実ファイルでuser/projectの追加・同値置換・競合・削除・再読込・missing project初期化と空文書を確認し、終了します。

## 現在の登録を編集するHTTP API

通常のログインCookieとHost/Originの条件を満たすclient向けです。queryによる指定は受けません。読み取りと結果照会はCookieだけで使えます。変更には同じsessionで接続した実native WebSocketのwelcomeにある`connection_id`を`Soda-Connection-Id` headerで指定します。拡張自身のNDJSONへ管理権限を渡しません。

| POSTの宛先 | JSON本文 | 応答上限 |
|---|---|---|
| `/api/v1/extension-registrations/read` | `{"target":{"scope":"user"}}` | 128KiB |
| `/api/v1/extension-registrations/edit` | 下の例。実画面接続header必須 | 16KiB |
| `/api/v1/extension-registrations/operation` | `{"operation_id":"保持したUUID"}` | 16KiB |

projectのtargetは`{"scope":"project","workspace_id":"現在のworkspaceのUUID"}`です。サーバが現在のworkspaceと解決済みGit rootから保存先を決めます。任意のpath/rootを指定できず、root未解決は503です。UUIDは小文字の完全なnonnil表記だけを受理し、短縮形・URN・大文字を正規化しません。

readは`target/root/path/status/exists/version/document/problem`を返します。readyならexistsがboolean、versionが小文字hex64桁、documentが現在文書、problemはnullです。missingもready/exists=falseの空文書で、読み取りだけで.soda/fileを作りません。invalid/unreadable/unsafeではexists/version/documentはnull、problemは固定codeです。pathは表示用であり、IO用の入力に戻さないでください。読み取り中に内容やbindingが変化すると409等を返すため、読み取りから確認し直します。

readで得た`version`を使い、新しいoperation_idと、全体を確認した単一Entryの編集を送ります。**承認用candidateのdigestとversionは別の値です。**

```json
{
  "operation_id": "00000000-0000-4000-8000-000000000001",
  "target": {"scope": "user"},
  "version": "readで得た64桁のversion",
  "edit": {
    "kind": "add",
    "id": "my-rust",
    "entry": {
      "id": "my-rust",
      "execution": {"kind": "native", "program": "/absolute/my-extension"}
    }
  }
}
```

このUUIDは形式の例です。操作ごとに新規生成してください。replaceもidと全Entryを送り、idはEntryのidと一致させます。removeは`{"kind":"remove","id":"my-rust"}`だけです。JSONのunknown field、nested重複key、不正Unicode、深さ/件数/byte超過を拒否し、旧command等の別名を補いません。編集の明示POSTだけ本文128KiB、その他は8KiB、body待機5秒/handler10秒です。大きい本文の受信前と受信後、dequeue/effect ownerで認証と実接続を確認します。

編集recordのenvelopeは既存controlと同じ10fieldです。keyはserver生成の`registration:user:<id>`か`registration:project:<workspaceUUID>:<id>`、digestには確認したsource versionが入ります。changeは`kind:registration_add/registration_replace/registration_remove`、target/id/may_stop_runだけで、Entry本文を保持しません。controlとregistrationで結果照会の宛先を分け、同じsessionでも別domainのIDは404です。保持は両方で合計32件、確定後5分、処理中は削除しません。

queued/running/uncertainは確定前です。succeeded/failed/rejected/cancelled/timed_outとfile effect none/unknown/replaced、cleanup_incompleteを区別します。画面を閉じたり応答を読まなくても、受理した保存はサーバが所有します。timeout/503/切断・404・再起動によるrecord消失は未実行の証明ではありません。変更を自動再送せず、保持したIDを同sessionで照会し、保存済みの現在文書を読み直してから新しい明示操作を行います。

userの有効な登録は、保存後の通常再読込で実行対象になります。projectの新digestは自動承認せず、既存の承認APIで別に判断します。Replace/Removeは対象の現在runを受理後に停止する場合があり、file保存が失敗してeffect noneでも対象runの一時停止・再起動があり得ます。実行中の登録内容と同じ置換では不要な停止を避け、Addは既存runを停止しません。他の登録の内容と順を保持し、承認/無効stateをまとめて書き換えません。

`./scripts/smoke --extensions`は実Rust/Node peer・認証HTTP/WS・追加/置換/削除/再起動・project承認・応答未読/画面切断・保留IO/期限/停止と結果の所有を隔離して確認します。正式PSS/CPU/latencyと他OSの受入は、この確認に含めません。

## 画面から登録を追加・編集・削除する

ヘッダーの「拡張の登録」を開きます。「保存する範囲」でユーザー設定か、現在のワークスペースに対応するプロジェクトを選び、表示されたルートと保存先を確かめてください。プロジェクトはサーバーが解決したGitルートを使い、任意のパスは入力できません。未作成の設定は空の一覧となり、読むだけではファイルを作りません。不正・読み取り不能・安全でない設定は診断を表示して保存を止めます。

「Rustの登録を追加」「Node.jsの登録を追加」は入力例を開きます。最初はenabled=falseです。実行先をサーバー上の絶対パスへ直し、id・args・許可・view等のJSON全体を編集してください。登録は別プロセスで動き、OSの隔離環境ではありません。既存登録は「編集」で全項目を読み、IDを変更せず置換します。IDの変更は追加と削除を明示して行います。省略項目は現在形式の既定値になります。入力64KiB、全体16件・64KiBなどの通常制限を適用します。大きな既存登録では整形用の空白で上限を超えないよう、全項目を保持した詰めたJSONで表示します。

「確認へ進む」で保存先・確認した版・JSON全文を確認してから保存します。取消は保存しません。ユーザーの有効な登録は保存後に実行対象となり、プロジェクトの新内容は「拡張機能」で別に承認が必要です。更新・削除は対象の実行を一時停止する場合があり、保存失敗でも停止・再起動は起こり得ます。他の登録や順序、承認・無効状態はまとめて変更しません。同じ内容の置換は「変更なし」となります。

手動編集等と競合したら、新しい内容を読み直して確認し直してください。再接続やワークスペースの変更では確認した版を無効にし、入力はコピー用に残します。「入力を破棄して読み直す」で現在の内容から始め直せます。古い入力へ新しい版を自動で付け替えません。保存先の明示変更・閉じる/Escapeは未送信の入力と確認を破棄します。

送信後は保存結果、操作ID、file effect、回収の問題を確認できます。送信したJSONも結果欄からコピーできます。画面を閉じてもサーバーが受理した処理は続き、同じsessionで開き直すと既知のIDの結果を確認できます。変更は自動再送しません。表示中の自動照会は2秒間隔・1操作累計30回までで、開き直しても回数を戻しません。通信失敗・404・上限後は「結果を再確認」で1回ずつ照会します。結果がないことは未実行の証明ではありません。不明を了承して進める場合も、現在の登録を読み直してから新しい意図として操作してください。

Tab/Shift+Tabで画面内を移り、ボタンはEnter/Space、Escapeで閉じます。JSON欄のEnterは改行です。確認では取消にfocusが移り、戻ると元の操作へ、閉じると入口へ戻ります。狭い画面でも本文をスクロールして操作できます。閉じた画面の観測は停止し、session失効時は入力・確認・保持した結果を画面から消します。設定ファイルの旧形式変換や初回移行は本体に含めません。
