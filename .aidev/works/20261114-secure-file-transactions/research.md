# 調査: 有限ファイルIOとcommit取消

## 調査の問い
same-fd read、相対fdでのrename/cleanup、workerの取消、lockの所有とstale処理、保証の限界を確認する。

## 判明した事実
- F1: 原典の設定/承認/state readはnofollow/nonblock→同fd stat→上限+1のshortread loop。元schema/storeの索引は20261114-extension-config-approval/research F4–F13、sourceはHEAD176b20258b2082fa92b70abebc07e08e3023caef。そこのfixture atomicTimeoutProbeは、atomic helper開始後のtimeout返却→gate解除後approved保存を再現した。今回はdomainを移さず共通IOでこの窓を閉じる。
- F2: Linux open/openatの一次manページ https://man7.org/linux/man-pages/man2/open.2.html はfdがpathの後の差し替えに影響されず開いた対象を参照すること、O_NOFOLLOWは最後の成分だけ、O_CLOEXEC/EXCL/NONBLOCKの意味を説明する。Rust/nixでsame-fd検査は可能だが、ancestor全体の安全をNOFOLLOWだけで保証してはならない。root/projectのancestor policyはdomain側へ残す。
- F3: nix0.31.3のlocal source fcntl.rs openat:274、renameat:425、sys/stat.rs fstat/fstatat/mkdirat:236/248/470、unistd.rs unlinkat:1643/getuid:1760をrootが直読。openatはAsFdからOwnedFdを返し、renameat/unlinkatはdirfd相対で使える。safe wrapperで実装でき独自unsafe syscallは不要。fs/user featureが必要。今回UIDは原典のgetuid同様real uidを使う。
- F4: renameの一次 https://man7.org/linux/man-pages/man2/rename.2.html は同じfilesystemでtargetの原子的な置換、dirfd相対renameatを説明する。fsyncの一次 https://man7.org/linux/man-pages/man2/fsync.2.html はfileとdirectoryの永続化の違いを説明する。原典atomicFile.ts:9–26はfsync無し。今回もatomic replacementを保証範囲とし、電源断時の永続化やnetwork filesystemでの完全な結果確定を推測しない。
- F5: Tokio1.54.1 local task/blocking.rs:83–125をrootが直読。spawn_blockingは既定上限が大きく、開始済み処理はabortできず、runtime終了が待つ場合がある。単にfutureをdrop/timeoutして新しいworkをspawnすると残処理が増えるため、permit/busyを実closure完了まで保持する必要がある。公式docs版URLはこの環境のwebで取得できなかったため、pinned local library sourceを一次根拠とする。
- F6: Linux flock一次 https://man7.org/linux/man-pages/man2/flock.2.html とnix fcntl.rs Flock:1038–1110をrootが確認。Flock::lock(File,LockExclusiveNonblock)は所有Fileとadvisory lockを束ね、fdのcloseまで所有を保てる。inodeがpathからunlinkされることや非協調processを防ぐOS sandboxではない。新Rust peerのstale処理にもnonblocking flockを使えば、活動中の新Rust leaseを期限だけで削除しない。旧Nodeはflock非対応なので、混在peer/network FSの強い同時実行保証は未検証として区別する。
- F7: 原典ApprovalStoreのlockはwx0600/pid:random8bytes、stale30sにmtime/ino/content二重確認、自分のmarkだけfinally削除。新層は同じ可読mark形式を保ちつつ、read上限/uid/type/nofollow/identityを強化できる。元のfile内容だけでは敵対的な同UID processを止められないことは原典にも明記されている。試験は協調peerと明示的な置換を対象にする。
- F8: getrandom0.4.3の一次docs/manifestを前workで確認済み（https://docs.rs/getrandom/0.4.3/getrandom/、MIT OR Apache-2.0、fill）。Tokio1.54.1/nix0.31.3は既存依存。乱数/暗号を自作しない。default crateはstd型だけ、runtime/ioはoptionalにできる。

## 影響範囲
新crates/persistとworkspace Cargo/lock、release smoke/config/docsのみ。extension-hostのdomain schema/approval/stateはこのworkで変更しない。共通層の公開契約が固まった後にconfig-approval T4へ戻る。

## 実現性 / リスク
既存safe APIでLinux実装可能。開始済みFS syscallは取消不可なので、commit権取得後をInProgressとして追う必要がある。IO停止中もworkerは上限2に留めるが、その2つが止まると新workはBusyになる。runtime shutdownの有限時間や他OS/native/network FSの成立を合格扱いにしない。cleanupのpath再評価で新しいinodeを消さず、pinしたdirfd/identityを使う。同UIDの悪意あるrename/replayやroot権限をsandboxすると主張しない。

## 実装アンカー
- A1: 新crates/persist/src/{lib,error,operation}.rs — worker/phase/outcome/WriterGate。
- A2: 新crates/persist/src/{file,atomic,lock}.rsとlinux実装 — same-fd read/dirfd/lease/temp。F2–F7が一次根拠。
- A3: workspace Cargo.toml/Cargo.lock、既存crates/extension-host/Cargo.tomlのTokio/nix pin（参照のみ）。getrandom0.4.3 local manifest/API。
- A4: 新crates/persist/tests/{files,atomic,locks}.rsとexamples/persistence_smoke.rs、operation private unit tests。
- A5: scripts/smoke/.aidev/config.yml/AGENTS.md/README.md/docs/compat.md/docs/migration/progress.md、config-approval architectureのoperation契約。

## 実装時の注意 / designへの申し送り
OperationContextとOS handleはworker内だけで使える型にする案（Contextを公開Cloneしない、thread-bound !Send/!Sync marker、result TはSend+'static）。Callerにはcancel handleとpending completionだけを渡す。これによりfile/lease/tempのDropがworker permit解放より前に済む構造を取れる。

cancelとcommitはCASで順序を一意にする。prepareでcancelが勝てば新しいrename不可、commitが先ならInProgressで結果確認し、panic/後続errorでも既に置換した可能性をNoneへ落とさない。worker slotはtry_acquireで取り、内部queueを増やさない。WriterGateはworker closureへguardを移し、timeout/dropだけではbusyを解除しない。

read limitはcallerが指定し、limit+1 overflowを拒否/try_reserveで失敗を固定errorへ。設定のような小さな値を既定と誤認して将来session全体へ不適切な恒久上限を入れない。write先は所有private parentを要求し、tempをcreate時0600/dir0700で作る。temporary cleanupは既知の自分のentryだけをidentity確認して行い、再帰rmを公開APIにしない。leaseにはadvisory flockを保持し、staleも一時取得して再確認する。古いソフト/非協調peerとの全競合解決は別の検証課題。
