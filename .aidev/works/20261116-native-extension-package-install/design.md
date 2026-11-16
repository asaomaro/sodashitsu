# 仕様: 現在パッケージの導入管理と実行前検証

## 概要 / 設計方針
現在extensions.jsonのEntryを唯一の管理元とする。導入物はUUIDごとのprivate directoryに準備し、登録更新一回をpublic commitにする。別台帳/旧形式reader/変換処理は作らない。listは小さなheaderだけを読み、enableと各起動で全fileを検証する。事前準備の残存はpublic登録effectから独立して報告する。

## 対象範囲
persistの限定file API、host registration/store/LaunchResolver、package header/導入store、sodactl plugin、serverの実resolver、Vueのcurrent DTO/asset、各scoped testsとsmoke/docs。新管理画面は追加しない。研究の概算31–35製品fileに基づき、親tasksで導入・一覧と管理・起動検証の二つに分ける。結合検証は親に置く。

## 依拠する既存の事実
- `research.md F1/F9`、`registration/wire.rs::EntryData`、`web/src/extensions.ts::registrationEntry`: current形状はstrict。双方を明示更新する。
- `research.md F2/F3`、`store/edit.rs::write_inner`、`persist/src/operation.rs::Context`: whole-source CASと一回commit。配置から同じContextを使う同期接点は新規追加する。
- `research.md F4`、`persist/src/file.rs::ParentDir`: pinned directoryとNOFOLLOWがあるが準備file用APIは未提供。
- `research.md F5/F6`、`controller/runtime.rs::Controller::prepare/start_one`: resolverはbounded worker内、前後の承認/epoch recheckがある。実serverがresolverを設定する。
- `research.md F7/F8`、`bundle.rs::Package::parse`、`manifest.rs::Manifest::bind`: 有界形式/hash検査とdisabledの登録生成を再利用する。
- `research.md F10`、`store/root.rs::resolve_project_root`: project実起動rootの解決条件を維持する。

## インターフェース / データ構造
### 現在の管理参照
Entryにoptional `package`を追加。Noneは通常の未管理登録で、serialize時は省略する。Someのstrict形状は `{storage_version:1,install_id:UUID,digest:sha256,registration_digest:sha256}`。UUIDはnon-nilのcanonical lowercase、両digestはlowercase64hex。不正/version違いは拒否し、旧形状推測はしない。

registration_digestはpackageを除きenabled=falseに正規化した現在Entry JSONのSHA256。Entryの実行/権限/表示/cwd/descriptionを結び付ける。enabledだけの変更では変わらない。署名・承認ではない。packageを外した編集は利用者が通常登録へ明示変更したものとして扱い、管理コマンドは拒否する。

### 保管配置
userは`STATE/packages/UUID/{package.header,payload/...}`、projectは`ROOT/.soda/packages/UUID/{package.header,payload/...}`。UUIDをpathに使い、manifest.idをdirectory名に使わない。headerは元containerのprefix+headerを保存し、payloadは宣言順の元bytes。reserved metadataはpayloadと分離する。directory0700、file0600/宣言executableなら0700。root/祖先/子のsymlink・別owner・unsafe modeを拒否する。選択scope以外を探索しない。

`PackageHeader`はprefix/headerの形状・限界・宣言とrecord対応を検査するが、payloadを検証したとは扱わない。元header bytes、期待total、file metadataとmanifestを取得できる。Packageの全検査は同じheader検査を再利用する。全digestは元headerと宣言順payloadを連結した値で照合する。

### IO接点
persistに同じContextでのcreate-only準備fileと有界literal entry一覧を追加する。準備fileはpublic登録commitをclaimしないと明記し、失敗時の自己fileだけをidentity付きで片付ける。既存targetに書かない。file最大8MiB、header128KiB+12、directory各走査上限1024entries、全宣言tree上限1024entries、深さ8。FD/workerは実完了まで保持する。

ConfigEditStoreにはtrusted同Context inspect/edit接点を追加し、既存async APIも同じ実装へ接続する。同期editもvalidate/lease/source CASを通り、commit内の追加検査はResultを返す。独立したnested workerは起こさない。package Storeは共有OperationPool/WriterGateで受付、同じContextで準備・最終登録を行う。default10秒、CLI1..120000ms、同一Store writer1/既存pool上限を維持する。

## 振る舞いの詳細
### install
入力はCLI指定local現在containerと明示scope。rootをcanonicalかつ非linkで検査し、現在登録が正常か先に読む。containerをstable FDで32MiB以内に読み全検証し、対象OS/archを確認する。既存同idは未管理/registration_digest不一致ならConflict。更新なら既存参照を検査し、新UUIDへ導入する。旧code/dataを上書き/削除しない。

private packages/UUIDをcreate-onlyで準備する。UUIDが既存なら拒否する。各payloadとheaderを有界書込し、配置を全検証してから現在登録の最終SourceVersionを取得する。準備前snapshotとのEntry/他設定の変更を確認し、無関係な同時編集を見失わない。自身によるdirectory初期化だけは既存storeの規則に沿って扱う。最終登録はdisabled Entry+package参照をAdd/Replaceし、LockLease/CAS/commit内の配置検証を通す。何らかの既存承認を新digestに転用しない。

artifactは準備開始後には失敗/取消でも残り得る。結果は`artifact:{install_id,state:retained|complete}`を含め、登録のeffect none/unknown/replacedと別に示す。残存fileを自動再利用/再実行しない。caller dropでもworkerと結果追跡の所有を維持する。再試行は利用者の明示操作だけ。

### list
入力scopeの現在Documentをread-onlyで読む。root/登録が本当に無ければ空、invalidならerrorで初期化/修復しない。最大16登録からmanagedだけを返し、id/install_id/digest/enabled、headerのmanifest/version/target、状態`unverified|missing|invalid`を示す。正常headerでもpayload整合性は未検証と明記する。read失敗を成功した完全一覧に見せず項目状態へ記録する。未管理登録は一覧へ勝手にpackageとして載せない。

### enable / disable / remove / update
入力は明示scopeとid。操作時snapshotのSourceVersionを使い、現在managed参照以外を変更しない。enableはregistration_digest、headerとmanifest.bind、scope/root/target、厳密file inventory/owner/mode/hash/container digestを検証し、enabled=trueへのCASとcommit内の再検証を行う。projectの画面承認は別操作のまま。

disableはpayloadを開かず現在managed Entryのenabled=falseだけをCASする。手動変更の他fieldも保持し、破損でも停止意図を記録する。removeはpayloadを開かずregistration_digest対応を確認して現在EntryだけをCAS削除し、code/dataは保持する。参照付きEntryの手動変更で対応不明ならremove/updateをConflictとし、disableは可能。updateはinstallと同じ新UUID/disabled/再承認を守る。

### 実起動
LaunchResolverにContext付き検証接点を追加。既定はmanagedを固定エラーで拒否し、未管理は通常selectへ渡す。server adapterはDesired.scope/rootとserver state directoryから保管位置を決めて全検証し、manifest.bindとの対応を確認後だけRegistered.selectする。entryから任意rootを受け取らない。prepare前後の現在権限/承認/epoch recheckを維持する。start/restart/reload/enableから同じ接点を通り、検証不可をtrueに置き換えない。管理資格情報や偽画面grantは渡さない。起動済codeを毎周期全hashしない。

### CLI / Vue
既存pack/inspectを保持し、`plugin install INPUT (--state-dir DIR|--project-dir DIR)`、`plugin list SCOPE`、`plugin enable|disable|remove ID SCOPE`と共通timeoutを追加する。scopeはちょうど一つ。引数不正はIO受付前に拒否。現在signal/期限/実commit settlement driverを再利用し、JSON成功/失敗とも登録effect/cleanup、配置残存があればartifactを出す。終了0成功、2input/format/conflict、1IO/unsupported/cleanup、124deadline、130INT、143TERM。出力損失でもeffectを失わない。

Vue current validatorはpackage省略/正規Someの鍵集合を明示的に検査し、編集で消さず往復する。現在編集画面の操作/フォーカスを変えない。schemaテストと実served assetsの既存画面確認を行う。

## ドメイン固有の考慮 / エラー処理
UUIDは導入instance、manifest.idは作者の識別子。管理ref/hashは作者認証やOS隔離ではない。検査は一時点の整合性で、同一UIDの後続改変/開いたcode以外への動的アクセスは封じない。Node依存は作者が宣言fileに含めるか実行環境側で提供し、自動npm/build/hookを実行しない。非Git projectのhost認識は現状のexplicit project指定対応に従い、未完成の親機能を受入済みとしない。

全errorは固定kind/stage、元path/payload/credentialをDebugへ流さない。登録commit中の取消・deadlineは実完了まで所有し、publish後timeoutも124/effect=replacedを維持する。artifactの残存をcleanup成功と取り違えず、削除失敗はcleanup_incomplete。listは全payload検査をしないのでverifiedとは表示しない。既存コード/dataへのrecursive cleanupは行わない。

## 受け入れ基準との対応
- AC1: CLI入力のRust/Node containerを全検証し、明示scopeと新UUIDへ準備、Manifest.bind由来disabledの一回登録commitを実IO/CLIで検証する。
- AC2: scopeの現在登録と小さいheaderから有限一覧を返し、missing/invalid/unverifiedを区別、空stateのread無副作用を実IOで検証する。
- AC3: CLIの明示id/scopeからcurrent管理操作・新UUID更新を行い、破損disable/保持remove/別project承認を検証する。
- AC4: current SourceVersion、登録binding、pinned file identityを入力に競合/取消/期限/公開不明を検出し、実IO gatesとCLI JSONでartifactと登録effectを確認する。
- AC5: 実Desiredとserver state/root、現在画面承認を入力に、実server resolverで全起動経路を検証し、tamper/欠落/対象/root mismatch/失効を拒否する。
- AC6: current未管理Entry/SDKとmanaged Entry双方のDTOを入力に既存scoped tests/served Vue/再起動を確認し、旧readerを追加しない。
- AC7: 子のunit/契約、親の実CLI/Rust+Node実server/current grant/外部committed smokeを分け、重要task/cross/fresh finalと必要修正負対照の証跡を残す。他OS/正式性能は未検証とする。
- AC8: 実コマンドとerror JSONを入力に手順/残存時の確認/更新/削除/制限を文書化し、親T7の残サービス等を開いたまま次へ進む。
