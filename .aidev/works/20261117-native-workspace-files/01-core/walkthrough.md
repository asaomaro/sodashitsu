# レビューガイド: PJファイルのprimitive / Core

## 目的 / 境界
新規利用向けnative PJファイル操作のpure producer。private state向け既定を維持したまま、明示PJの有限読込/検索と既読fileの競合検出保存を用意する。この子には実認証/PJepoch/HTTP/served UIはなく、後続02/03と親統合で受け入れる。

```mermaid
flowchart LR
 A[private default / project opt-in] --> B[pinned parent descriptors]
 B --> C[stable bytes / metadata / hash]
 C --> D[opaque read ticket]
 D --> E[reopen / old metadata + hash]
 E --> F[private temporary / original mode]
 F --> G[final file check / actual current predicate]
 G --> H[owned rename / real effect + cleanup]
 B --> I[bounded names / metadata soft cutoff]
 I --> J[literal search / depth + matches + deadline]
```

## 読む重点
- persistのDirectoryPolicyは明示opt-in。既存ParentDir.open/private UID/forbidden022とPreparedWrite.prepare0600を維持する。namesはsafe openat literal`.`で独立位置/CLOEXEC descriptorを得て有限に読み、metadataはO_PATH/NOFOLLOW。Metadata.linksがactual nlinkを保持する。
- current DTOはmapだけ、wire enumsはstring literalだけ、nullableもmandatory。serde deriveだけでは配列/外部tag objectを受け付けるため、実before-fix失敗後に共通map visitor/string enumを実装した。ReadTicket/ProjectSpecは非Deserialize。
- fs.readは同descriptorのstable bytes/全Metadata/hash。project root/parent chain/leaf名を再検査し、mode/uid/nlinkから保存対象を判定する。
- fs.writeは初回とtemp後の2回、既読metadata/hashを照合し、IO検査の後に有限current predicateを呼ぶ。predicateは実認証ではなく02が接続する境界。guard外で既存Contextがrename/cleanupを所有し、Core関数のErrだけで保存無しと断定せずContext monitorも読む。
- list/searchはsoft cutoffとhard Contextの二層。listのmetadata loopもcutoffを確認してpartial/limitedとし、最後の実parent検査を省かない。searchは親descriptorを再帰frameへ保持し続けず、有限namesだけを持つ。

## 検証 / 制限
99 unique（persist65＋Core34）/32有効負対照、各taskとcrossの点検。taskcheckのmust3は修正/再点検済み。正式外部committed release smokeとfresh finalはtest-result/reviewへ追記する。

外部writerとの最終check→rename raceを一般renameで完全CASにする保証はない。ACL/xattrsの完全保持/fsync durability/他OS/正式性能は未受入。認証/epoch/journal/owned scheduler/lease/shutdown/HTTP/GUI、Git/remote/operator/desktopと上位全機能は未完了として継続する。
