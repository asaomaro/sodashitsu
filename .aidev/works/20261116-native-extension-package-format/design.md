# 仕様: 現在パッケージの作成と検査

## 概要 / 設計方針
新crate `sodashitsu-extension-package`をpure manifest/containerとoptional `io`へ分け、sodactlのローカル`plugin pack/inspect`から利用する。小さい厳密JSON headerと連続raw payloadの単一形式とし、Node/Rustコード、依存解決やhookを実行しない。旧JSON+Base64形式を読む分岐を作らず、通信JSONの上限も変更しない。導入/台帳/登録更新/起動は次work。

## 依拠する既存の事実
- research F1/F2、registration/mod.rs Execution/Entry::from_value/Allow/MainView/View、wire.rs EntryData: 現在Entryは絶対実行先とscopeを検証し、enabled既定true。portable manifestは別に検証し、将来bindで絶対パス/falseを明示する。
- research F3、protocol/src/json.rs Limits/parse/encode: 厳密JSONは最大8MiB。headerだけ小さいLimitsを使い、binary本体をJSONへ入れない。
- research F5–F8、persist/src/file.rs ParentDir/BoundedFile、atomic.rs CreateOnly、operation.rs Outcome/Cancellation: basenameとdescriptorへ固定した読取、stable read、既存target非置換と実worker終端の追跡を再利用する。fsync durabilityはない。
- research F9/F10、sodactl main/client/Cargo、trust/mod.rs、現在SDK実例: CLIの独立module/JSON結果、既存SHA-256 APIと実payloadを利用できる。旧package資料F4は機能在庫だけとし新形式へfallbackしない。

## 対象範囲
新crateのCargo/lib/error/manifest/bundle/ioと3組のtests、workspace/lock/CLI依存とplugin module/main/tests、smokeと作者docs。約18–23product filesを見込み、current host/SDK/Vue製品ロジックは変更しない。後続導入はこのcrateの検証済みManifest/Packageとbindを使う。

## manifest / portable execution
source根の`soda-plugin.json`を厳密JSONとして読む。最大64KiB、深さ12/node8192、deny_unknown_fields。schema_version=1だけを受ける。形は次の通り。

```json
{
  "schema_version": 1,
  "id": "observer",
  "version": "1.0.0",
  "name": "Observer",
  "description": "paneを観察する拡張",
  "execution": {"kind":"javascript","entry":"extension.mjs","args":[]},
  "files": [{"path":"extension.mjs","executable":false}],
  "allow": [],
  "main_view": null,
  "views": [],
  "on_unresponsive": "pass"
}
```

必須はschema_version/id/version/name/description/execution/files、allow/views/argsは空、main_viewはnull、on_unresponsiveはpassを通常既定とする。idは現在registrationの識別子、versionは先頭ゼロ無し0〜u32上限の数字3組、name1〜80/description0〜200の制御文字無しUnicode scalar。executionはjavascript（entryは.mjs）またはnative（entry、args、target必須）。native targetは`{"os":"linux|macos|windows","arch":"x86_64|aarch64"}`の一組で、native entryのFileSpec.executableはtrue。JSはtargetを持たずNode実行を指定し、最低Node24の製品方針をdocsへ明記する。targetは作者の宣言であり機械語の検証や実機受入とは呼ばない。

filesは1〜128、順を保持する。各pathは1〜200 ASCII bytes、1〜8のsegment（各1〜64）、文字は英数字/underscore/hyphen/dotだけ。絶対・空segment・`.`/`..`・backslash/colon・末尾dotとWindows予約basename（CON/PRN/AUX/NUL/COM1..9/LPT1..9、拡張子を除いて判定）は拒否。ASCII casefoldで重複/親子のfile衝突を拒否し、rootのsoda-plugin.json自身はfilesへ含めない。entryはfiles中に正確に存在する。実行許可bitはmanifestの意図で、sourceのmodeから自動取得しない。通常補助ファイルも明示したboolだけを後続導入へ渡す。

Allow/MainView/View/Unresponsiveは現在公開型を使う。argsの64個/個別8KiB/総32KiB、権限/表示の詳細は一つの仮の絶対package根へbindしてEntry::from_valueへ通し、検証を二重実装しない。portable root/name/version/targetとFileSpecはpackage metadataとして保持し、Entryにないfieldを捨てて「全metadataが登録に入る」とはしない。

## container / 検証値
`.sodaplugin`は次の一形式だけ。

```text
7 bytes ASCII SODAPKG | 1 byte version=1 | u32 LE header byte length
header UTF-8 JSON | file0 raw bytes | file1 raw bytes | ...
```

headerは最大128KiB、深さ16/node8192、shapeは`{"manifest":<上記manifest>,"files":[{"path":"...","bytes":123,"sha256":"64文字の小文字hex"},...]}`。manifest単体のcanonical JSONも64KiB以内であることを確認する。file recordはmanifest.filesと個数・順・pathが完全一致し、bytesは0〜8MiB、raw payloadを順に過不足なく切り出す。全containerは32MiB以内（12byte prefixとheaderも含む）、末尾余剰/切断・長さoverflow・hash違い・未知版/fieldは拒否。空fileは有効だがentryを空にしてもコードが動くと保証はしない。payloadの累計/offset演算はchecked、header長はbodyを扱う前に検証する。

SHA-256はfile raw bytesの整合性、container全体のdigestは配布物の識別に使う。作者署名/コード安全/登録承認ではない。headerの空白/順が違う別bytesは別digestでよく、旧版byte一致は受入条件にしない。

pure APIは検証済みprivate fieldを持つManifest、Package<'a>（入力bodyを借用）、Builder。Manifest::parse/as_value、Package::parse/manifest/files/file_data/digest/metadata、Builder::new/push/finishを公開する。pushはmanifestの次fileと一致しない/上限超過で拒否し、失敗したbuilderは以後使えない。finishは不足を拒否。payloadを一つの有界Vecへ集め、header生成後にtry_reserve_exact→resize/copy_withinでprefixを先頭へ挿入し、全payloadを別Vecへ複製しない。入力Package解析はpayloadを複製しない。IO packはこのVecと最大8MiBの現在file buffer、header等の作業領域を保持する。capacity/allocator/serdeの一時領域はheap/PSS保証とは呼ばない。

## 現在Entryへのbind契約
`Manifest::bind(root, scope, os, arch) -> Result<Entry>`を提供する。rootはUTF8絶対パス/現在PATH_BYTES以内、entryをjoinした結果も現在Entryで検証する。nativeはtargetと指定OS/archの完全一致が必要で、不一致はUnsupportedTarget。JSはnodeパス無しの現在Javascriptへ、nativeは現在Nativeへ変換し、args/description/allow/main_view/views/on_unresponsiveを維持、enabled=false/cwd=Noneを明示する。root/targetは導入側の入力であり、bind自体はfilesystemや登録・承認/実行許可を変えない。name/version/target/files等はPackage側に残り、後続台帳はそのまま保持する。

## IO / 所有とsourceの意味
optional `io`のStoreはcaller提供のOperationPoolを共有し、pack/inspectは一つのoperationとして受ける。CLIはpool limit1/既定10秒。開始時のpath bytesは4096以内でabsolute、CLI相対pathは明示current_dirへ結合する。packはsourceのlexical末尾slash/dotをcomponentsで除いてから根のsymlink_metadataを確認してdirectory/identityを固定し、ParentDir::open結果とも一致させる。根より内側のpathはsegmentごとParentDir::open_child、fileはBoundedFile::open_at/ReadPolicy::privateを用いread_stableする。根のsymlink自体と内部symlink/特殊ファイル、group/world書込/他ownerは拒否する。明示rootに至る祖先のcanonicalizeは許容する。root/current descriptorは読取と公開前に再検証する。

manifestだけ64KiB、各fileだけ8MiB、Builderで全量を検査する。宣言外を列挙/読取せず、環境/実state/自動依存探索を含めない。各fileは自身のread前後で安定したbytesだが、全sourceを同時点のsnapshotとして凍結するものではない。collectしたbytesとmanifestから自己整合する配布物を作る。source/hookを実行せずsourceへ書かない。

出力はuser所有でgroup/world非書込の既存parentへPreparedWriteをprepareしCreateOnly公開する。親/targetを固定し、private staging cleanupを保持する。既存outputが通常file/link/directoryでも置換しない。最終basenameは元OsStrのliteral末尾と一致させ、末尾slash/dotで別名へ組み直さない（親内の通常dot表記は許容）。`--force`や暗黙suffixは無し。原子的な新規公開であり停電時のfsync durabilityではない。manifest/source/outputに不正があれば既存targetは残す。SIGKILL/OS強制破棄後のstaging消去は保証せず、cleanup_incomplete/effectを隠さない。

inspectは明示inputをBoundedFile::open、ReadPolicy max32MiB/expected_uid=None/forbidden_mode022でread_stableしPackage::parseしてmetadataだけ返す。配布物内のentry pathをopenせず、検査先のtreeへ展開しない。inputの最終symlink/特殊ファイルは拒否、親は利用者の明示pathを使う。OS file IOはGNU Linux受入、他OSはUnsupported。pure codecはOSに依存しない。

Storeの戻り値は`persist::Result<Operation<Result<Report,FormatError>>>`。IO失敗はouter persistence error、形/整合性はinner固定FormatError。cleanupの真実はCancellation::settledでも照合し、nested domain結果だけでtarget effectを失わない。ContextがworkerとFD/stagingを最後まで所有する。cancel/timeoutはcancelled/TimedOutを返してからもsettlementまで待ち、CommitInProgressはpending.waitで実終端を得る。単にtimeoutした時点をcleanup完了とは呼ばない。

## CLI / エラー処理
```sh
sodactl plugin pack SOURCE --out OUTPUT [--timeout-ms N]
sodactl plugin inspect INPUT [--timeout-ms N]
```

厳密に一回のflag/引数だけを受け、timeoutは1〜120000ms、未知/重複flagは入力エラー。HTTP URL/token/session不要。stdoutは結果一つのJSON、stderrは固定カテゴリのJSON。pack成功は`{status:"packed",id,version,digest,files,bytes,effect:"replaced",cleanup_incomplete:false}`。inspect成功は`{status:"verified",digest,bytes,manifest,files:[path,bytes,sha256,executable],effect:"none",cleanup_incomplete:false}`（filesはこの4fieldを持つobject配列）。raw payload/実absolute source path/任意OSエラー本文は自動出力しない。ユーザーが明示inspectしたmanifest本文はmetadataとして表示する。

exit0成功、2入力/形式/整合性/既存出力衝突、1IO/cleanup/unsupported、124期限、130SIGINT/143SIGTERM。エラーJSONにもeffect:none/unknown/replacedとcleanup_incompleteを載せる。error categoryは固定FormatErrorまたはpersist Kind/Stage、任意パス/内容をmessageへ転写しない。

CLIはpack/inspect時だけSIGINT/SIGTERMの受け口を先に設置し、signalとOperation::waitをselectする。signal到来は一度cancelを要求し、その後operation/pending/settlementを追跡し終えて結果を出す。開始済みcommitは中断要求後も公開され得るため、signal受領時は実effectを示して130/143、期限は124とし、成功0へ丸めない。通常完了時はsignal receiverをdropする。TokioのOS handlerはそのprocess寿命へ残るため、plugin一命令のprocess内だけで登録し、別CLI命令のprocessはこの初期化を実行しない。OSがIOを無期限停止する場合は、後処理待ちに硬いwall-clock上限を保証しない。作者のコード/hookを起動する回避策は無し。

## 検証 / ドメイン固有の考慮
schema/実Entry bind、containerのexact/over/truncated/unknown/tamper、rawbinary/Unicode/0bytes、builder poisonをunitで検証する。filesystemはprivate Tempと実symlink/FIFO/permissions/source/output状態で検証し、内部test hookでread/commit/cleanupを保留してcancel/deadline/identity/衝突を実IOへ通す。CLIは隔離HOME/minimalenv/cwdでpack→inspectを実行し、current SDKのRust release binaryとNode作者例をdataとして扱い、登録/実行/副作用が無いことを確認する。恒久`--package-format`を追加し既存20smokeを保持する。taskごとlocal commit、重要状態/所有taskcheck・cross・fresh final、修正負対照のactual build→厳密復元を省かない。

親T7は未完了。install/台帳/有効化・整合性再検査/削除・業務servicesは次workへ継続し、形式作成だけで管理機能完成とはしない。元repo/固定参照/実serverとstateを変更しない。

## 受け入れ基準との対応
- AC1: requirementsのmanifest/検査metadataをManifest/Packageの厳密形・target/整合性/非実行APIで満たす。
- AC2: 現在Entry（research F1/F2）と実Rust/Node SDK files（F10）を入力に、bindのfalse/絶対化/表示維持・対象判別と実CLI pack/inspectを確認する。
- AC3: 宣言/配布bytes/実filesystemを入力に、厳密JSON・portable path・FD型/権限・長さ/hash/過不足・構造/総量の負試験を行う。
- AC4: 明示SOURCE/OUTPUT/INPUTとmanifest filesだけを入力に、ローカルCLI JSONと副作用の不在を実processで検証する。
- AC5: user出力と実operation/FD/staging（F5–F8）へ衝突/中断/期限/IO失敗を与え、CreateOnly/settlement/effectと状態不変を確認する。
- AC6: code/static/scoped IO/CLIと既存20入口へ追加した21本のcommitted外部smoke、独立点検/fresh final/負対照を証拠とし、Linux/pure範囲と未検証を記録する。
- AC7: 新docsと実例から作成/検査/limits/hash/所有を辿れ、親T7へ導入/台帳/有効化/業務servicesの未完了を保持して継続する。
