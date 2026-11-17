# 調査: PJファイルサービスの所有と最小画面

## 調査の問い
Q1 既存file/persistを再利用できるか。Q2 current PJ/認証/ABAとIOの接点。Q3 元機能の対象と限界。Q4 UIの開閉/確定/取消/keyboard/focus。Q5 保存lost replyと外部writerの扱い。

## 判明した事実（変更前snapshot）
- F1: `persist/src/file.rs:343 ParentDir` はoperation Contextを借用し、root/childのidentity/current名とowner・modeを確認する。open/open_child/verify_currentは現在UID＋forbidden022固定。`atomic.rs::PreparedWrite::prepare`はprivate temporary 0700/data0600を作り、commit_with_checkはcommit claim→呼出側predicate→親/temp/lease再検査→rename、target effect/cleanupを別記録する。実research-probes/persist-mode.rsを隔離/tmpで実行し、0755 fileが0600へ変わり、0770 project parentは拒否されることを確認（同log）。設定/state用途の既定をそのままPJ editorへ流用できない。fsync durabilityは提供しない（atomic.rs先頭）。
- F2: `persist/src/file.rs::ReadPolicy/BoundedFile` は最大byte/UID/modeを指定でき、open_atはpinned ParentDir相対のNOFOLLOW/NONBLOCK/CLOEXEC、read_stableは読込前後同descriptor Metadata一致を確認する。Metadataはidentity/type/uid/mode/len/mtime/ctimeを持つがnlink無し。ParentDirのraw Fileはprivateで、安全な公開directory listing APIはまだ無い。preparedwriteは現在のfile mode保持APIが無い。
- F3: `artifacts/src/file.rs::SelectedFile` はproject-relative chain/root/fileをpinし再検査し、chunk読込とrootidentityを提供する。HTTP artifact/task read専用で、directory一覧や任意テキスト編集保存を担当しない。今回これを無理にeditorの状態台帳にしない。`types.rs::RelativePath` は用途ごとの管理領域/空rootpathをまだ表現しない。
- F4: `runtime/panes/source.rs::current_with_revision/instance_version/with_version/publish` は同じpublicationのdocument/epochを返し、Source guardで有限同期遷移を行う。instanceepochは拡張instance向け、workspaceのPJ-only epochはまだ無い。全体revisionはfocus/layoutでも進み、長い編集ticketへそのまま固定すると無関係な操作も失効する。projectの変更/解除/往復だけを判定するworkspace epochが必要。
- F5: `runtime/apps/grants.rs::CallerGrant` はactual AuthService.verify_sessionとClientsを毎回確認するprivate能力。ownerはsession verifierで、ConnectionGrantと同session確認もできる。ただしapps-private moduleに置かれnewはapps親のみ。`http.rs::authenticated/session`と`http/apps.rs::policy/preflight/caller/viewer`がauth/body-limit/shape境界の既存アンカー。未認証で巨大bodyを先に読む経路を作らない。
- F6: `persist/operation.rs::OperationPool/WriterGate/Context/Outcome/PendingWrite` は有限blocking worker、precommit取消、commit後のactual settlement/cleanup/effectを所有する。Operation Dropは取消intentで、ContextはThread bound。`runtime/storage.rs::settle_domain`と`extension-host/src/store/edit.rs`は結果/cleanup/effectをmergeしowned pendingを待つ例。既存StateFiles namespace leaseはshutdownの終了判定へ接続済み。HTTP caller futureだけにaccepted IOを預けない。
- F7: 固定参照の`docs/workspace-tools.md`/`packages/server/src/workspace/WorkspaceTools.ts::run`はPJ明示、list/read/write/search、UTF8/NUL/512KiB、single hardlink、管理領域除外、read hash照合、search100/visit5000/depth24/5秒、list2000を実装する。Gitは同moduleだが別sliceに分離可能。外部writerの最終確認→rename間raceを完全に防げない点はdocsにも明示する。これらは機能調査材料であり旧camelCase/operation名の互換契約ではない。
- F8: `web/src/App.vue`はcurrent workspaceとnative `<dialog>`による既存topology操作、`components/ExtensionManager.vue`もdialog/世代/cancelRead/戻りfocusを使う。`display-focus.ts`はiframeのcurrent head/FocusLeaseであり、一般modalをiframeとして登録する場所ではない。Browser harnessは実server/current WS/private child環境を使え、失敗logはprivate→秘密を除いたrepo evidenceへ記録する。

## UIの規範（rootによる一次資料照合）
[WAI APG modal dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) は開くと内部focus、Tab/ShiftTabを内部に保ち、Escapeで閉じ、起点消失時は論理的な別起点へ戻す。破棄確認は破壊的でない選択を初期focusとする。
[HTML Standard dialog/details](https://html.spec.whatwg.org/multipage/interactive-elements.html) はmodal dialogとdisclosureのnative部品を定義する。今回のフォルダはnative button/listまたはdetails/summaryで展開し、独自ARIA treeの複雑な矢印規則を作らない。既存native dialogと同じTab/Enter/Space、編集textareaの通常操作を使う。未保存のEscapeはまず破棄確認、取消はeditorへ戻る。背景はmodalでinertにし、capture keyboardやwheelのPTY漏洩も実browserで確認する。確立pattern間の食違いではなく、未保存保護を閉鎖前確認に加える。

## 影響範囲 / 実現性 / リスク
current IO primitivesの局所拡張（明示project directory policy・bounded descriptor listing・nlink・元mode保持）、新workspace-file Core、server Sourceのworkspaceepoch/有限service/journal/auth HTTP、Vue clientと最小dialog/関連tests/docs。既存private stateのUID/mode/default契約は緩めない。新unsafe/pre_execやshell/外部検索コマンドは不要。全体数十fileを超えるためarchitecture→単層splitが適切。

## 実装アンカー
- A1: persist/src/file.rs `Metadata/ReadPolicy/BoundedFile/ParentDir` — 同descriptorとoperation-bound IO、policy/listing/nlink拡張候補。
- A2: persist/src/atomic.rs `PreparedWrite::prepare/commit_with_check` — current private defaultとowned effect/cleanup、明示元modeを保持する入口候補。
- A3: persist/src/operation.rs `OperationPool/WriterGate/Outcome`、server/runtime/storage.rs `settle_domain/StateFiles` — actual worker/namespace lifetime。
- A4: server/runtime/panes/source.rs `publish/with_version`、source/instances.rs `next` — PJ-only epoch計算と同publication読取。
- A5: server/runtime/apps/grants.rs、http.rs、http/apps.rs、runtime/mod.rs Shared、transport.rs shutdown — actual auth能力の共通化/ルータ/body/preflight/終了結線。
- A6: web/src/App.vue、components/ExtensionManager.vue、client.ts、protocol.ts、display-focus.ts、tests/harness.ts — currentworkspace/dialog/世代/実browser。新WorkspaceFiles.vue/files clientは未実装。
- A7: 新crates/workspace-files/src のDTO/FS/検索とserver/runtime/files — 現在存在しない新module。上記primitiveとcurrent domainへ直接つなぐ。

## 実装時の注意
read-only一次資料: /workspaces/sodashitsu-main-live-assistant-agents @176b20258b2082fa92b70abebc07e08e3023caef。build/install/write禁止。元repo/実state/稼働process/資格情報も不変更。test UIの成功を別WS観測で代替しない。検索はliteralでありregexp/Gitignore全解釈ではない。filesystemの非UTF8名/過大path等のskip・limitは黙って完全成功としない。mode変更/owner/ACL・xattrs/特殊bitをどう扱うかをdesignへ明示する。

## designへの申し送り
明示project policyを追加してもprivate既定は維持する。通常mode保持とsinglelink/owned fileの編集を分ける。保存はserver-known read ticketを一度だけ消費する設計が候補: 既知ticketのstatusで結果を読み、期限切れを新規保存へ変換しない。ticket/上限/残存期間はdesignで数値化する。scopeとread metadata/hash、作業前/commit時actual current guardの順を明示する。全guard内でIO/await/通知/最後のFDdropをしない。commit後の失効と外部writer race限界を区別する。残Git/remote/operator/desktopと上位全機能を受入済みにしない。

### root一次source追補
既存PJ設定はdomain/src/app_operations.rs::AppEdit::SetProjectとweb/src/components/AppManager.vue::setProjectに存在する。新file APIで別のPJ設定保存を作らない。使用中nix0.31.3のdir.rs:107 `Dir::from_fd`はsafe OwnedFd受領、fcntl::openatもOwnedFdを返す。fcntl(F_DUPFD_CLOEXEC)はraw i32なので新unsafe変換は採らず、pinned parentからtrusted literal `.` をO_DIRECTORY/O_NOFOLLOW/O_CLOEXECでopenatし独立位置のdescriptorを得てDirへ渡す。relative user pathとして`.`を許す変更ではない。OperationPool::with_limitは現行1〜2なので専用pool2を使い、数値を勝手に拡大しない。
