# runtime検証（進行中）

## T1
- `cargo test -p sodashitsu-server --lib inspection`:6 unique pass（t1-positive.log）、fmt pass。actual AuthService/Source/StateFilesの別owner/runtime/失効/停止/PJ ABA/無関係publication、非更新owner照合の実memo時刻/expiry/logout/reset/accepted shutdownを確認。
- t1-negative.log:6 logical guard negativesはactual compile/named FAILED/exact bytes+SHA復元。owner一致、PJ binding gate、非更新、expiry、closing、個別owner照合。filtered/repeated実行は6へ重複加算しない。fixtureの認証はactorの実initialize/token/loginで作り、架空grantや実資格情報は使わない。bridgeが非Deserializeであることはprivate field/実constructor/serde未実装の直接読解で確認し、private module visibilityのエラーをcompile-fail証明として数えない。
- T2 owner/cache/IO、T3 actualHTTP/startstop、外部smoke/cross/fresh final/served Vueは未実施。

## T2（taskcheck R2通過）
- `cargo test -p sodashitsu-server --lib runtime::work`:27 unique pass、warning無し（t2-positive.log）。T1 auth3/bridge3の関連6 pass、auth単独featureのcargo check/fmt pass（各t2-*.log）。計33 unique、同じtestの反復は加算しない。
- t2-negative.log:13 actual compiled/named FAILED mutation variants、exact bytes/SHA全復元。11 logical policies（expiry lifecycleの3箇所を1policyとする）。same-runtime preflight、final Source gate、global/owner count・global bytes、inactive row課金、actual worker namespace lease、期限の掃除/inspect採用/read公開、closed observerの非採用、admission失敗時の既存保持、worker fault通知。timeoutだけの失敗/compile error/survivorを加算していない。
- private実AuthService/Source/StateFiles/Core/FSでactual body/resource、owner/runtime/ABA/無関係publication、refresh/同owner退避/他owner保持、count/byte/TTL、public書込Document quota非消費、one IO/queue4・pending abort、worker cancel/observer deadline/取消されたshutdown待ち、IO後の失効/Source変更/期限/observer abort、inactive rowが実参照settlementまで課金されること、worker panic/owner abortを検証。
- owner abort時は他managerもfaultで停止するため総Arc数のbaseline差だけでは証明にならない。初回のtest仮定失敗はt2-arc-assumption.log。公開所有者を全て外し、実StateFiles::openがStateInUseのまま、worker解放後にWeakが消える実namespace検査へ補強。通常observer cancelではactual workerの追加leaseも直接確認。gate senderのdrop/disconnectもblocking waitを解放するため、assert失敗時に取り残さない。
- observer after-IO testはshutdownで誤採用を隠さないよう、別ownerの後続要求が完了してから元owner row無しを検査する。admission失敗の原子性も同ownerの既存rowが残り読める実fixtureで確認。
- 最初のtestコードのmatch区切りcompile errorはt2-initial.logに保持し負対照へ加算しない。HTTP/Shared必須startstop/外部smokeはT3、served Vueは03-ui/親へ残す。

- T2 R1の最終guard修正: t2-final-guard-before.logはactual auth/Source検査後、実records lock待ち中のhard deadline（inspect/read）・inspect TTL・logoutの4 named FAILED。t2-final-guard-negative.logは最終guardのpublication_liveだけを除いた同じ4 compiled named FAILED、timeout-only無し、exact bytes/SHA復元。結果準備前とguard内の両方でactual caller/status/stop/deadline/TTL/observerを共通検査する。通常testは27 unique、関連6を含め33 unique。最終guard追加は1 logical policy/4 variants、既存と合計12 logical policies/17 variants。

## T3（実装・点検前）
- actual Server/HTTP/private rootsの10 unique pass（t3-http-positive.log）。実cookie/owner、候補metadataとrule/skill/resource本文、strict shape/duplicate/path/content type、16KiB body、method/unknown namespace、Host/Origin/query、work固定errorのsanitize、logout、通常restart後old catalogue拒否と新ID、cancelされたHTTPでもactual IO settlementまでserver stop/namespaceを保持することを確認。
- t3-negative.log: 5 compiled named unit failures（namespace auth先行、body budget、content type、work error sanitize、実IO shutdown join）と、actual sodaを再buildした2 process assertion failures（startup CODEX_HOME/CLAUDE_CONFIG_DIR）。全exact bytes/SHA復元。7 variants/6 logical policies（startupの2設定を1policy）、timeout-only/compile failures無し。
- 恒久 `scripts/smoke --work-inspection` を追加。Core、非更新auth ownerと内部bridge、runtime、actual HTTP、独立private binaryの通常起動/認証/actual WSのPJ設定/固定source/本文/resource/invalid/通常restart/fresh ID/shutdownを実行する。HOME/PATH/cwd/state/PJ/config/portはprivate、tokenは実initialize/loginの結果だけで出力しない。Vue/CLI/operator/machineへの結線はこの子では未検証。
- process smoke初回のtest仮定失敗はt3-binary-assumption.log: 一度書き換えたSKILL.mdの内容だけ戻してもReadTicketの実metadata版は戻らず、従来catalogueのreadを拒否する正しい挙動だった。manual inspectでactual新catalogueを取得する試験へ修正し、t3-binary-positive.logでpass。本体に救済/互換処理は追加しない。

- T3全体回帰の初回は333 pass/2 fail（t3-server-lib-before.log）。既存の保存失敗/CAS fault時に、追加work ownerが外部Clients::Faultを自身の終了失敗へ読み替え、server.shutdownのPersistenceをShutdownIncompleteへ変えた。実poolをjoinした後の自身のworker failureだけをownerのfailureに保持し、外部faultは既存transportのPersistence判定へ返す修正を行う。

- 上記全体回帰修正後のserver libは336 unique pass（t3-server-lib-positive.log）。外部faultのsettled ownerはOk、自身のworker Internalはjoin済みfailureとして保持。t3-fault-negative.logはこの2判定を個別に壊した2 compiled named failures/exact復元。T3合計7 logical policies/9 variants（unit7/binary2）。T1/T2/T3 runtime対象は44 unique、そのうちwork28/HTTP10/bridge3/auth3、336には既存server回帰を含み重複加算しない。

- mutation全復元後のwork28とactual debug binary再build/process smokeもpass（t3-work-restored.log/t3-binary-restored.log）、fmt/sh syntax/Python compile pass。HTTP fixtureのadminはprivate root注入。production binaryのadminは固定 `/etc/codex/skills` なのでprocess smokeはその非存在を起動前にlexistsで検査し、実インストールがあれば走査前にfailする。任意admin rootをproductに追加しない。現在環境は非存在、正式外部smokeでも同じ前提を検査する。
