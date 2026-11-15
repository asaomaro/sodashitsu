# 調査: 製品拡張ホスト接続

## 調査の問い
- Q1: 現在の登録・承認・実行機能はどこまで存在するか。
- Q2: 実サーバのstate/session/pane/認証・終了所有とどう接続できるか。
- Q3: 公開できる状態・ログ、取消と上限の境界は何か。

## 判明した事実（変更前）
- F1: `controller/runtime.rs::Controller::{new,start,reload,restart,stop,resources}`は実プロセス・maintenance・失効を管理する。`Options::new`には絶対state_dir/session_root/home_dirが必要。ambient envを継承せず、base_envは空。Files::new（`controller/reconcile.rs:182`）はstate_dir/extensions.jsonとstate_dir/extension-state.json、session_root/extension-approvals.jsonを使う。
- F2: `controller/reconcile.rs::desired`はuser enabledをEligible、projectはdigest/rootに一致する明示承認がある時だけEligibleにする。既存coreの承認は画面Ports::is_screenを要求しdefault false（`controller/ports.rs::Ports`）。今回画面権限を作る必要はない。
- F3: `controller/ports.rs::NoServices`はext.features/ext.panesのみ広告する。`controller/pump.rs::panes`がAuthority.panesでscopeを絞り、送信時revisionも検査する。`model.rs::SessionSnapshot::validate`はpane Valueのid/workspaceIdと所属、4MiB等を検査する。
- F4: `Controller::snapshot`はDesiredに対応するView（decision/state/run/failures/digest/last_exit）を返す。logは上限200行×4096bytes、droppedを返す（runtime.rs::log, logs.rs）。Problemにはscope/path/messageがある（reconcile.rs::Problem）。
- F5: `Controller::stop`はstop_cut後、管理下completionを3秒待ち、報告complete/writeを返す。維持taskは弱参照で停止後通知待機。resourcesは子・IO・request・management・poll・writeを診断する。IO実完了をstopのcompleteだけから推測できない（runtime.rs::stop,ensure_maintenance,resources）。
- F6: `runtime/mod.rs::Server::start`はStateFiles::open→auth→Hub→Shared→transport managerの順。StateFilesはserver.lockを所有するArcで、`storage.rs::ServerLease`がcanonical private state_dirを持つ。transport::runはClients.stop後、connections/clients/panes/authをdrainする。ServerHandle DropもClients.stopする。
- F7: `panes/mod.rs::Hub::{current,changed}`はaccepted domainのArc<SessionDocument>を提供する。domain/model.rsのWorkspaceはid/cwd/tabs、Paneはid/label/cwd/shell。project_dir属性はdomainにはない。Hub preflight上限64pane。currentにはPTYのrun状態は含まれない。
- F8: `http.rs::admit`は全routeでHost/Origin/query、body8KiB/5秒とhandler10秒を検査する。authenticated/sessionが通常Cookieを扱う。既存Hub::callはbounded channelへsecret付き受理後caller取消でもownerが処理する。
- F9: `launch.rs::build_environment`は既存Sodashitsu capabilityキーを削除しcurrent contextだけ注入する。任意API_KEY等はscrubしない。prepareでuser cwd省略時Options.home_dir、projectはrootとなる（runtime.rs::prepare）。Node未指定時PATHを使い、nativeはNode不要。

## 影響範囲 / 実装アンカー
- A1: crates/server/Cargo.toml/runtime feature — controller feature付きextension-host依存追加。
- A2: runtime/storage.rs::StateFiles — pinned directoryの内部getter追加。別のpath推測を避ける。
- A3: runtime/extensions.rs（新規）— controller/owner・snapshot変換・bounded管理受付・観測。
- A4: runtime/mod.rs::Server::start,Shared / transport.rs::run — 受付/終了・lease所有の接続。
- A5: runtime/http.rs::router,authenticated — current API追加。
- A6: server/tests/extension_runtime.rs（新規）— native fixtureとNode fixture、認証・reload・scope・終了の実サーバ試験。
- A7: scripts/smoke / .aidev/config.yml — 現行server smokeを使う。恒久smokeの追加方法は既存serverモードをcoding前に確認。

## 実現性 / リスク
新依存の技術評価やWebの最新情報は不要で、ローカル確定実装を接続する変更。外部ネットワーク参照はしていない。課題は管理future取消・終了順と、controllerの内部worker完了までserver.lockを失わない所有。read-only pane連携でも非同期watchの遅延を文書化する必要がある。

## 実装時の注意
- Controller::restart/reloadをHTTP handlerで直接awaitするとcaller取消で途中futureが失われる。所有taskへ移す。
- 偽の画面権限・HTTP secretを拡張向けに生成しない。現段階NoServicesだけで読取機能は成立する。
- 実HOME・参照repo・稼働PTYを試験で使わず、登録/プロジェクト/Nodeの全入力をfixtureにする。

## designへの申し送り
- ユーザー登録の省略cwdは明示state_dirとし、登録cwdで利用者が指定できる。home推測を導入しない。
- base_envはPATH/LANG/LC_ALL/TZの通常変数だけ、HOMEはstate_dirを明示。資格情報は渡さない。必要な拡張環境の追加方針は後続設定サービスで扱う。
- approval/state/user設定は同じprivate server state_dirに置き、一つのleaseで所有する。スキーマは既存currentをそのまま使う。
