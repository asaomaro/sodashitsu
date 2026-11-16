# 調査: 現在パッケージの導入管理

変更前の基点は59f20d2。一次コードをrootで直読した。

## 調査の問い
- Q1: 台帳と現在登録を二重管理せず導入できるか。
- Q2: 配置と登録の取消・commit・後処理をどう所有できるか。
- Q3: host/packageの依存を循環させず全起動で検証できるか。
- Q4: 読取コストと変更範囲はどの程度か。

## 判明した事実
- F1: 現在EntryはstrictなEntryDataから作られ、通常のNative/Javascript実行と権限・表示を含む。package情報はまだない。Document編集は他Entryと順序を保持する（`crates/extension-host/src/registration/wire.rs::EntryData`、`registration/edit.rs`）。管理情報を追加するならRustとVue両方のcurrent schemaを更新する必要がある。
- F2: ConfigEditStoreはwhole-source SourceVersionとLockLeaseで編集を直列化し、public登録をPreparedWriteで一度だけcommitする。inspect/editはそれぞれpoolに受付するため、配置から同じContextを渡す同期接点は未提供（`crates/extension-host/src/store/edit.rs::ConfigEditStore, inspect, write_inner`）。SourceVersionはEntryの承認digestではない。
- F3: Contextのcommitは一度だけ。ParentDir::create_child_privateはpersistent初期化で、後続失敗後にもディレクトリが残り得ると明記されている。これはpublic登録commitではない（`crates/persist/src/operation.rs::Context`、`file.rs::ParentDir::create_child_private, initialize_child_inner`）。配置済みcodeの存在と登録の公開結果を別々に報告する必要がある。
- F4: ParentDirは開いたdirectory FDとidentityを保持し、子をNOFOLLOWで開く。BoundedFileはprivate owner/mode/byte上限とstable-readを提供する。一方、未公開artifact用のcreate-only file書込と有界entry一覧のpublic APIはない（`crates/persist/src/file.rs::ParentDir, BoundedFile`）。新しい低層APIが必要。
- F5: package crateはhostのregistrationに依存する。逆向き依存はcycleになる（`crates/extension-package/Cargo.toml`）。HostのLaunchResolverはOptions経由で差し替え可能で、Controller::prepareの既存有界blocking worker内から呼ばれる。start/restart/reloadはこの準備を通る（`crates/extension-host/src/controller/runtime.rs::LaunchResolver, Options, Controller::prepare, start_one`）。server側が両crateへ依存するadapterならcycleを避けられる。
- F6: hostはprepareの前後に登録・scope・承認をrecheckしてからepoch付きadmitを行う（同`start_one`）。実serverはScreenPortsに現在のClientsを渡しており、固定grantは不要（`crates/server/src/runtime/extensions.rs::Host::start`、`extensions/control.rs::ScreenPorts`）。
- F7: packageは全hash/サイズ/順序を検証する借用parserだがheader単独APIはない。headerは最大128KiB、container32MiB、file8MiB、宣言128個（`crates/extension-package/src/bundle.rs::Package::parse`）。小さいheader読取による未検証一覧と、起動時の全payload検証を分けられる。
- F8: Manifest::bindはroot/scope/targetからdisabled Entryを作る（`crates/extension-package/src/manifest.rs::Manifest::bind`）。この結果と現在Entryの対応を検証すれば、実行path/args/権限等の手動変更も検出できる。
- F9: Vue object validatorは鍵集合の完全一致を要求する（`web/src/protocol.ts::object`、`web/src/extensions.ts::registrationEntry`）。packageのある現在Entry/ない通常Entryの双方を明示して扱う必要がある。新しい操作画面は本workでは追加しない。
- F10: project rootはexplicit folderかcwdからGit rootを解決する。現在server snapshotはproject_dir未提供でcwdを使う（`crates/extension-host/src/store/root.rs::resolve_project_root`、`crates/server/src/runtime/extensions.rs`）。非Git projectの実行条件を、未実装の設定機能まで完成したようには記述できない。

## 影響範囲
persistの限定的file API、host registration/store/launch seam、package header/store、sodactl plugin、server resolver、Vue DTOと配布asset、scoped tests/smoke/docs。概算31–35製品fileで高結合のため、親tasksで二つのsubtaskへ分ける候補とする。

## 実現性 / リスク
実現可能。二つの台帳をtransactionとして更新する必要はない。最終登録一回をpublic commitとし、先行したartifactをUUIDで識別できる。ただし配置の取消と残存、最終CAS内のidentity再確認、既存登録とmanifestの対応は仕様化が必要。検査後の同一UIDによる外部改変をOS隔離として防ぐものではない。

## 実装アンカー
- A1: `registration/wire.rs::EntryData`、`registration/mod.rs::Entry` — 現在管理参照とその検証。
- A2: `store/edit.rs::ConfigEditStore, write_inner` — 同一Context編集・最終条件確認の追加接点。
- A3: `persist/src/file.rs::ParentDir` — create-only準備file、有界directory読取。
- A4: `extension-package/src/bundle.rs::Package` — header単独の構造検査と元headerの取得。
- A5: `controller/runtime.rs::LaunchResolver, Controller::prepare` — Context付き検証と未提供時の拒否。
- A6: `server/src/runtime/extensions.rs::Host::start` — 実検証resolverの設定。
- A7: `sodactl/src/plugin.rs` — 既存signal/期限/実IO完了待ちdriver。
- A8: `web/src/extensions.ts::registrationEntry` — current DTO。新規管理UIの実装箇所は対象外。

## 実装時の注意
ParentDir::openはcanonicalizeするためroot linkを字句検査せず受け付けてはいけない。sourceversionを承認digestに使わない。Contextを重ねてworkerを待たない。未管理の現在登録は正規機能で旧形式ではない。登録削除後もcode/dataを保持する。負対照では他build/点検と同時にsourceを変更しない。

## designへの申し送り
current Entryの管理参照を唯一の権威とする案を採り、保管headerはmetadata/検証材料に留める。準備fileの残存を明示し、public登録のeffectを流用しない。子1で導入・一覧と未検証managed起動拒否、子2で管理操作と実server検証を完成し、親で結合検証する。
