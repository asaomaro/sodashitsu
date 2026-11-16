# 拡張の配布物を作る・検査する

Rust/nativeとNode.jsの拡張を、現在形式の`.sodaplugin`へまとめられます。作成・検査はRust製のローカルCLIで行い、拡張コード・build/install hook・依存の自動インストールは実行しません。現在の受入対象はGNU Linuxです。

```sh
sodactl plugin pack /absolute/source --out /absolute/private-output/example.sodaplugin
sodactl plugin inspect /absolute/private-output/example.sodaplugin
```

sourceと出力の親は、利用者が所有し、group/worldに書込を許可していないディレクトリを使います。出力の親は事前に作ってください。共用書込の`/tmp`直下には作成できません。相対パスも使え、明示した現在の作業フォルダを基準とします。既存の出力は、通常ファイル・link・directoryのいずれでも置換しません。上書きの`--force`や自動の別名作成はありません。

この入口は配布物の**作成と検査**です。install/update・導入台帳・登録への反映・enable/disable/removeは後続です。作成・検査・Entryへの変換だけで、登録・承認・コード実行は行いません。手動で実行先を登録する方法は[現在の登録形式](extensions-registration.md)、作者の通信処理は[Rust SDK](extension-sdk.md)と[Node SDK](node-extension-sdk.md)を参照してください。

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

この試験はpure契約、実FD/IO・取消/期限/commit/cleanup、実CLIのJSONとsignalを検証し、Rust SDKのrelease binaryとNode SDK一式を実際のデータとして作成・独立hash照合します。配布物を導入・実行する試験ではありません。他OS実機・正式資源比較、導入台帳/有効化/削除・業務services等の残作業は[親の進捗](migration/progress.md)に残ります。
