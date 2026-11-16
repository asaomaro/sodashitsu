# 構造設計: portable packageとIO公開

## アーキテクチャ概要
pure codecは環境/実行/IOを持たず、検証済みManifestと借用Package、有限Builderだけを提供する。optional IOは既存persist worker上でroot/FD/出力stagingを所有する。CLIがoperation/cancellation/pending/settlementを追跡し、結果とeffectをJSONへ出す。既存host/SDKは変更せず、current Entryへの純粋bindだけが将来導入の接点となる。事実の根拠はresearch A1–A6/F1–F10、公開契約/上限はdesign。

```mermaid
flowchart LR
 Author[明示sourceとmanifest] --> CLI[sodactl plugin pack]
 CLI --> Store[Package Store / OperationPool]
 Store --> Read[ParentDir + BoundedFile / stable read]
 Read --> Manifest[Manifest strict JSON + current Entry検証]
 Manifest --> Builder[Builder / file SHA / raw payload Vec]
 Builder --> Write[PreparedWrite / CreateOnly / cleanup]
 Write --> Bundle[現在のsodaplugin]
 Bundle --> Inspect[plugin inspect / bounded read]
 Inspect --> Package[Package borrowed payload + hash validation]
 Package --> Metadata[明示metadata JSON]
 Manifest --> Bind[純粋bind / disabled Entry]
 Bind --> Future[次workの導入台帳と登録管理]
 Store --> Finish[actual worker settlement / target effect]
 Finish --> CLI
```

## コンポーネント / 依存
- `crates/extension-package/Cargo.toml`/`src/lib.rs`: workspace member/private crate、公開型の再export。pure側はserde/serde_json、protocol(json)、extension-host(registration)、sha2=0.11.1だけ。optional `io`がpersist(io)を追加する。新archive/native/JS実行依存は足さない。
- `src/error.rs`: 固定FormatError（Json/Shape/Version/Value/Path/Limit/Integrity/Truncated/UnsupportedTarget/Poisoned等）、入力や任意OS本文を持たない。IOは既存persist Error/Kind/Stage/effect/cleanupを保つ。
- `src/manifest.rs`: private wire types→検証済みManifest。portable path/target/version/metadata、現在Allow/Viewの再利用、純粋bind。private Wireからしか正常Manifestを作れず、serdeでvalidationを迂回する公開constructorを出さない。serializeは可能、deserializeはparse経由。
- `src/bundle.rs`: 8byte magic/長さ/厳密header→借用Package、file count/順/hash/offset/exact tail、全体digest。Builderはmanifest順に一つの有界payload Vecを伸ばし、最終prefixを同じVecへ入れる。失敗後poison。metadataはrawbytesを含まない型とする。
- `src/io.rs`（cfg io）: Store::new(pool)/pack/inspect。operation closure内だけでParentDir/BoundedFile/stagingを保持し、validation domain結果を内側/IOを外側として返す。既存API以外のunsafeや独自OS lockを導入しない。
- `crates/sodactl/src/plugin.rs`: ローカルargsと期限を検証、独立runtime/pool limit1を作り、signalを先に設置して一つのoperationを開始する。wait/interrupt/pending/settlementの一意のowner。main.rsはplugin分岐とusageだけを加え、既存client/debugは維持する。
- `tests/manifest.rs`/`bundle.rs`/`io.rs`、`sodactl/tests/plugin.rs`、`scripts/smoke_package_format.py`/smoke/config/docs: pure契約・実IO・実CLIと現行SDK payload。IO保留のprivate test hookはcfg(test)に限定し、製品envで失敗注入を作らない。

## インターフェース / データモデル
公開の詳細はdesignに従う。Manifestは所有metadataとFileSpec/portable executionを保持、current Entryはbindでその都度得る。Package<'a>はheader/Manifest/recordsを所有するがpayloadは入力byte sliceの範囲を借用し、file_data(index)もその範囲だけを返す。Builderはpayload/manifest/records/next/poisonを一意に持つ。返すVecはprefix込み32MiB以内で、IO writerへ移す。

| 資源 | 一意のowner | 終端/受渡し |
|---|---|---|
| header128KiB/manifest64KiB | pure parse/Manifest/Package | 検証後metadata。raw payloadをserdeへ渡さない |
| payload Vec32MiB以内 | Builder→完成Vec→IO closure | private stagingへprepare後に解放。file buffer最大8MiBは逐次回収 |
| input container32MiB | inspect IO closure | Packageは借用、metadataを取り出した後inputごと解放 |
| source root/親FD/現在file FD | 一つのContextに借用するguard群 | fileごとのread後/operation終了。root/current identityを再照合 |
| private staging/公開target | PreparedWrite/同一Context | CreateOnly commit→cleanup。失敗も証明した自分のentriesだけを回収 |
| pool slot / accepted IO | persist worker Resources | actual worker drop。caller取消/期限で放棄しない |
| operation / pending result / Cancellation | CLI driver | Outcome分岐で必ずpending.wait/settledまで追跡 |
| SIGINT/SIGTERM listener | plugin command driver | 最初のsignalでcancel、実終端後/通常終了にreceiver drop。Tokio OS handlerはplugin process寿命に残る |

32MiBはencoded保持でありallocatorやJSON metadata/現在file作業領域を含むheap/PSSではない。複数Store呼出を受ける上限はcallerの共有OperationPoolが管理する。CLIは1枠だけ。

## 処理フロー
1. CLI parse→runtimeとsignal setup→Storeへpath/timeoutを渡しoperation受付。signal setupに失敗したらIOを開始しない。
2. pack workerでroot metadataとParentDir identityを一致させる。manifestをstable read/parse、sourceの内側をbasenameごと開き、一つずつfileをread_stable→Builderへpush→bufferを捨てる。rootを再検証しfinishする。
3. outputの明示parentをpin→PreparedWrite::prepare→CreateOnly公開。対象の存在はrenameat2の条件で判定し、予備existsだけで上書きへ進まない。sourceを書かず任意hookを実行しない。
4. inspect workerはcontainerをbounded stable read→Package解析/hash→metadataへ変換。配布物内のpathをfilesystemで開かず、Entryへbind/実行/登録も行わない。
5. CLI waitはsignalを一度捕捉してcancel要求、その後は実終端を待つ。Finishedはinner domain結果とouter IOを分類、CommitInProgressはpending.wait、Cancelled/TimedOutはmonitor.settled。すべて最終settlement effect/cleanupも得てから出力する。signal/期限を成功0へ変換せず、実際に公開済みならeffect=replacedを示す。

## 設計判断
binary containerによりcurrent JSON/host budgetを変えず、metadataとpayloadの上限を別に保つ。任意archiveのpath展開/解凍処理・Base64全payload複製を不要にする。現在Entryへbindすることで型/権限/Viewの検証元を共有し、portable manifestに絶対pathや資格情報を入れない。既存persistの実IO owner/非置換/cleanupを再利用し、フォーマットと導入台帳を一つの責務へ混ぜない。

## tasksへの申し送り
manifest/bind→container/Builder→IO→CLI/恒久smoke/docsの4実装task、最後に正式test/review/deliverの確認taskを置く。前4taskはprotocol/状態/所有/public APIを扱う重要taskcheck、純粋な追加docs/testはcrossへ集約。単一workで18–23filesの見積なのでsubtask化せず、超えれば実装前に再評価する。正式確認taskはcoding承認時未チェックのままにする理由をdecisionsへ残す。全体cross/committed外部21smoke/fresh finalと、修正のactual build負対照→厳密復元/再点検を行い、完了後も導入/台帳/有効化/削除へ継続する。
