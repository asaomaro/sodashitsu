# 拡張の配布物を作る・導入する

Rust/nativeとNode.jsの拡張を、現在形式の`.sodaplugin`へまとめられます。作成・検査はRust製のローカルCLIで行い、拡張コード・build/install hook・依存の自動インストールは実行しません。現在の受入対象はGNU Linuxです。

```sh
sodactl plugin pack /absolute/source --out /absolute/private-output/example.sodaplugin
sodactl plugin inspect /absolute/private-output/example.sodaplugin
```

sourceと出力の親は、利用者が所有し、group/worldに書込を許可していないディレクトリを使います。出力の親は事前に作ってください。共用書込の`/tmp`直下には作成できません。相対パスも使え、明示した現在の作業フォルダを基準とします。既存の出力は、通常ファイル・link・directoryのいずれでも置換しません。上書きの`--force`や自動の別名作成はありません。

作成・検査に加え、明示した範囲への導入・更新・一覧・有効化・無効化・登録削除を利用できます。導入は無効の登録として保存します。サーバーは管理対象の内容を各起動・再起動の前に検証します。手動で実行先を登録する方法は[現在の登録形式](extensions-registration.md)、作者の通信処理は[Rust SDK](extension-sdk.md)と[Node SDK](node-extension-sdk.md)を参照してください。

## ブラウザから導入する

既存画面の「設定」→「拡張機能」に、配布パッケージの一覧があります。設定を開いたときと手動の更新時に、利用者のHOME、サーバーの起動フォルダ、現在認識しているプロジェクトと、それぞれの`plugins/`・`.soda/plugins/`・`.soda/packages/`を調べます。直下の現在形式の`.sodaplugin`だけが対象で、ソースフォルダや旧形式は導入しません。プロジェクトの探索は最大32か所、配布物の検査は最大64件のため、一覧に出ない場合は下記CLIから明示して導入してください。

導入先・許可・digestを確認して導入します。**導入直後は無効**です。拡張一覧で明示的に有効化すると、配置した内容を再検証して有効な登録を保存します。プロジェクトの拡張は、さらに現在の内容への承認が必要です。利用者による停止状態も自動では解除しません。

確認した配布物や導入先が変更されていた場合は導入を拒否します。候補の期限切れでは一覧を更新し、改めて内容を確認してください。同じid・digestが導入済みの配布物は候補から除きます。明示的な再導入にはCLIを使います。

操作結果には、コードの配置結果と登録の保存結果を分けて表示します。配置完了だけでは有効化や起動の成功を意味しません。応答を受け取れなかった操作は、同じ操作IDで結果を確認し、自動では再送しません。承認履歴の取消は、現在の登録と異なる保存済みの承認についても内容を確認して行えます。

## CLIからの導入と一覧

```sh
sodactl plugin install ./example.sodaplugin --state-dir /absolute/state
sodactl plugin list --state-dir /absolute/state
sodactl plugin install ./example.sodaplugin --project-dir /absolute/project
sodactl plugin list --project-dir /absolute/project
sodactl plugin enable example --state-dir /absolute/state
sodactl plugin disable example --state-dir /absolute/state
sodactl plugin remove example --state-dir /absolute/state
```

範囲は`--state-dir`と`--project-dir`のどちらか一つを必ず指定します。指定する根は既存の、利用者が所有するcanonical directoryを使います。根のlinkや別の実パスを指すaliasは拒否します。一覧は根や`.soda`、登録を作成しません。プロジェクトの実起動rootは現在のhostのproject解決条件に従い、cwdからの検出ではGit rootが必要です。

導入は全fileのhash・宣言・実行bit・native対象環境を確認し、userは`STATE/packages/UUID/`、projectは`ROOT/.soda/packages/UUID/`へ配置します。各導入物には元headerと`payload/`があり、directoryは0700、fileは0600または宣言に応じて0700です。登録は現在のextensions.jsonだけで管理し、別台帳は作りません。最後の登録更新だけを確定点にします。作成時だけ必要な旧版移行/初回引継ぎ処理は含みません。

同じidの管理対象を再導入すると、新しいUUIDを作り、再び無効にします。古いcodeや利用者の制作データは削除しません。手動登録や管理参照に対応しない手動編集を上書きせず、同時編集は競合になります。管理参照・hashは作者署名や実行承認ではありません。project承認を自動付与しません。

enable/disable/removeのIDはmanifestに書いた現在の拡張idを完全に指定します。install_idのUUIDやpathではありません。scopeは同じくどちらか一つ必須です。enableは対象環境・root・現在登録との対応・file inventory/hashを全検証し、実際の更新直前にも検査します。既に有効な場合も検証し、変更がなければ元の登録bytes/modeを保ちます。成功はstatus=enabled/disabled/removed、id/install_id/action/enabled/changedを返し、removeのenabledはnullです。

disableはpayloadを読まず有効flagだけをfalseへ更新するため、code/headerが壊れていても停止意図を保存できます。手動変更でbindingが合わない場合も他fieldを保ったまま無効化できます。enableとremoveは現在bindingが合う管理登録だけを扱い、無関係な通常登録を管理対象とみなしません。removeは登録だけを外し、code・制作データを自動削除しません。壊れたpayloadでもbindingに対応する登録なら外せます。

projectはenable後も、現在digestに対する実画面からの承認が別途必要です。有効flagの更新は承認の代行ではありません。CLIはローカル設定を更新し、稼働中のサーバーが読み直すと起動・停止へ反映されます。製品serverはContext付き検証resolverを使い、通常開始/reload/restartの準備を全検証へ通します。host crateを単独で使う場合の既定resolverは未検証managedを拒否します。

payloadは配布時に宣言したcode/filesの保管先です。生成物や制作データはpayloadの外へ保存してください。追加・変更したpayloadは次の有効化/起動時の検証で拒否されます。更新や登録削除でも既存の保管先とdataを自動削除しません。

一覧は登録と小さいheaderを読み、`unverified`（payload未検証）、`missing`（必要な保管先/metadataの欠落）、`invalid`（metadata等が不正）を区別します。正常なheaderでも全file検証済みとは表示しません。payloadが外部から改変されても一覧がunverifiedのままになることがあります。全検証は有効化とserverの実行前に行います。未管理の通常登録はpackage一覧に含めません。

install成功は`status:installed`、id/version/digest/install_id/enabled:false/updatedを返します。list成功は`status:listed`とpackagesを返します。installの受付後の結果には、登録のeffectとは別に`artifact:{install_id,state}`を含めます。stateは`not_created`（導入物は未作成）、`unknown`（配置の結果不明）、`retained`（不完全な配置が残り得る）、`complete`（配置完了）です。completeは登録成功や、その後の外部改変がないことを保証しません。

中断・期限・競合でも準備済みcodeを自動削除しません。effectとartifactを確認し、登録をlist/現在の登録編集から読み直して判断してください。成功したか不明なinstallを自動再送しません。未登録の保管先が残る場合がありますが、自動再利用/実行はしません。directory初期化が先に行われ、後続失敗後に空の`.soda`やpackagesが残ることもあります。登録結果が不明なcodeを安易に消さないでください。SIGKILLや停電時の完全な後処理は保証しません。

厳密なinventoryと各fileのowner/mode/内容、元headerを含むdigest、scopeと登録の実行先を検証します。一時点の検査であり、同一OSユーザーによる検査後の改変を封じるOS sandboxではありません。依存や動的に読むfileを自動制限・取得しません。Nodeの依存は作者が宣言fileへ含めるか、実行環境側で用意してください。

## sourceのmanifest

根の`soda-plugin.json`で、明示した必要ファイルだけを指定します。Nodeの例です。

```json
{
  "schema_version": 1,
  "id": "node-observer",
  "version": "1.0.0",
  "name": "Observer",
  "description": "paneの情報を観察する拡張",
  "execution": {
    "kind": "javascript",
    "entry": "extension.mjs",
    "args": []
  },
  "files": [
    { "path": "extension.mjs", "executable": false },
    { "path": "data/help.txt", "executable": false }
  ],
  "allow": [],
  "main_view": null,
  "views": [],
  "on_unresponsive": "pass"
}
```

- schema_versionは1、idは現在の拡張idと同じ小文字・数字・hyphen/underscoreで64byteまでです。versionは先頭ゼロ無しの数字3組（各u32範囲）。nameは1〜80、descriptionは0〜200 Unicode scalarで、制御文字を拒否します。
- entryはfiles中の相対pathです。javascriptは`.mjs`とし、Node24以上を使います。必要なruntime依存もfilesへ明示してまとめます。SDKのようなローカルpackageはpackage.jsonと実行に必要なmoduleを一緒に含め、導入時のnpm installには頼りません。
- filesは1〜128件、各項目のpathとexecutableは必須です。executableは将来の導入先で意図する実行bitで、sourceのmodeを自動継承しません。manifest自身はfilesへ含めません。宣言外のファイルや環境・状態ディレクトリは収集しません。
- allow/main_view/views/on_unresponsiveは[現在Entryの定義](extensions-registration.md)を使います。許可はscript-html/agent-start/desktop-agent、追加viewは最大16件です。argsは最大64個・個別8KiB・総32KiBです。allow/views/args省略は空、main_view省略はnull、on_unresponsive省略はpassです。

Rust/nativeではexecutionとentryのexecutableを次のようにします。対象ごとに配布物を作ります。

```json
{
  "kind": "native",
  "entry": "bin/observer",
  "args": [],
  "target": { "os": "linux", "arch": "x86_64" }
}
```

target.osはlinux/macos/windows、archはx86_64/aarch64です。対象環境は作者の宣言であり、検査が機械語の内容や別OSの実機動作を証明するものではありません。現在のpure APIで導入先にbindすると、nativeのtarget一致を確認し、相対entryを絶対パスへ変換した**無効のEntry**を得ます。packageのname/version/files/targetはmetadataとして残り、権限・ビュー等は現在Entryへ渡ります。bindはfilesystemや承認の状態を変えません。

## パスと大きさ

pathはASCII英数字・underscore/hyphen/dotと区切りslashだけ、全体200byte・各segment64byte・最大8階層です。空segment、絶対path、`.`/`..`、backslash/colon、末尾dot、Windows予約名CON/PRN/AUX/NUL/COM1〜9/LPT1〜9を拒否します。ASCIIの大文字小文字を同じと見た重複と、あるfileを別fileの親directoryにも使う衝突も拒否します。

manifestは64KiB、配布物のheaderは128KiB、各fileは8MiB、**配布物全体はheader等も含め32MiB**です。厳密JSONの深さ/node上限もあり、未知版・未知field・重複key・不正UTF8等は拒否します。raw file内容はbinaryを含められ、検査時にコードとして解析・実行しません。これらはencoded dataの予算で、allocatorや読取中のfile buffer等を含むheap/PSSの保証ではありません。

source根そのものと根の内側のsymlink、特殊ファイル、他owner/group/world書込のfileを拒否します。根に至る利用者の明示pathの祖先はcanonicalizeします。source末尾のslash/dotで根のlink検査を回避せず、出力末尾のslash/dotを別名へ組み直しません。通常の`--out ./example.sodaplugin`は使えます。

各fileは同じFDを使ってread前後のmetadataを照合します。複数fileの全体を同時点のsnapshotとして凍結するものではなく、実際に収集したbytesから自己整合する配布物を作ります。出力はprivate stagingから新規に原子公開し、既存fileを壊しません。fsyncによる停電耐性は提供しません。

## 結果・中断・期限

stdoutには成功結果一つのJSON、stderrには失敗のJSONを出します。pack成功はstatus=packed、id/version/digest/files件数/bytes、inspect成功はstatus=verified、manifestとfileごとのpath/bytes/sha256/executableを含みます。raw payloadやsourceの絶対パス、任意OSエラー本文は自動表示しません。

両方にeffectとcleanup_incompleteを含みます。effectはnone（公開無し）、unknown（結果不明）、replaced（公開済み）です。packは既存fileを置換しないため、replacedは新規fileが公開された意味になります。cleanup_incomplete=trueなら、自分のprivate stagingの一部を回収できていない可能性があります。公開済みのfileや確認できないentryをcleanupで消しません。

| 終了コード | 意味 |
|---|---|
| 0 | 成功 |
| 2 | 引数・形式・整合性・既存出力との衝突 |
| 1 | IO/cleanup/未対応環境・結果出力等の失敗 |
| 124 | 期限を超過。effectを確認する |
| 130 / 143 | SIGINT / SIGTERMで中断要求。effectを確認する |

`--timeout-ms N`は1〜120000、既定10000msです。signal受け口はIO受付前に用意し、中断/期限でもaccepted IOと後処理を実終端まで追跡します。開始済みの公開処理は中断要求・期限後も完了する場合があり、その場合はeffect=replacedのまま130/143/124を返します。成功0へ丸めず、自動再送もしません。既存出力がある状態でpackを再実行すると衝突します。

OSがIOを停止させた場合の後処理待ちには硬いwall-clock上限を保証しません。SIGKILL等の強制終了後はstagingの回収を保証できません。TokioのOS signal handlerはplugin命令のprocess寿命へ残りますが、別のCLI命令ではこの初期化を行いません。

## 配布形式と確認範囲

現形式はASCII `SODAPKG`の7byte・版1の1byte・header長u32 little-endian・厳密UTF8 JSON header・file順のraw bytesです。headerはmanifestとfileごとのpath/bytes/sha256を持ち、順・個数・hash・過不足を検査します。末尾余剰、切断、破損、旧JSON+Base64形式へのfallbackはありません。

fileのSHA-256は内容の整合性、全体digestは配布物の識別に使います。verifiedは形式とhashの整合性を表し、作者署名・コードの安全性・実行許可ではありません。コードと要求権限の判断・導入/有効化は別の工程です。

```sh
./scripts/smoke --package-format
```

この試験はpure契約、実FD/IO・取消/期限/commit/cleanup、実CLIのJSONとsignalを検証し、Rust SDKのrelease binaryとNode SDK一式を実際のデータとして作成・独立hash照合します。さらに両scopeの導入・更新・有効化・破損時の無効化と登録削除、code/data保持を確認します。この経路では配布物のcodeを起動しません。

```sh
./scripts/smoke --extensions
```

こちらは実際のRust/Node配布物をCLIで導入してserverで起動し、現在の画面接続によるproject承認・更新後の再承認・失効と停止、通常の再起動と改変拒否も確認します。他OS実機・正式資源比較・業務services等の残作業は[親の進捗](migration/progress.md)に残ります。
