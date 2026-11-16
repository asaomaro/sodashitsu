# 決定記録

## D1: 親で凍結したdomain producerを六実装taskと正式確認へ分解
- 決定: current型/Rust mechanical consumer→pure plans→actual通常保存→Hub terminal所有→Source coherent publication→Vue/CLI baselineの順に直列実装する。T1〜T6は状態/protocol/所有を触るため重要taskcheck、各local commit。T7はtest/reviewで消化しcoding/check件数へ含めない。
- 理由: domain wireの変更は全consumerへ及ぶ。旧shape救済を入れずcurrentを同時更新し、actor/API/SDK/完成UIは凍結した後続03/04/05へ渡す。通常保存/再起動を移行コードと混同しない。
- 影響: 子の単独契約・実Hub/保存/Sourceと既存baselineを検証し、親が全actor/API/SDK/Vueを結合受入する。途中push/PR無し。

## D2: app構成planはDeserializeの無いtyped AppEditへ分離
- 背景: 既存workspace_operationはdomain Editを直接HTTPからDeserializeする（research A2のcurrent HTTP consumerを確認）。新appの宣言/grant/revision確認は03が担当する。
- 決定: ordinary Editは現在の端末/構造操作だけに保ち、app/view/projectはAppEdit→plan_appの純粋typed入力にする。AppEditにDeserialize/HTTP入口を設けず、03の別admission経路だけが渡す。公開app mutationの認可をordinary endpointで迂回できない。
- 影響: 親のpure Edit責務を二つの型へ整理する実装詳細。新API/権限方針や凍結scopeは変更しない。追加探索0（A2内consumer確認）。

## D3: 通常保存のactual settlementを有限monitorでcallerから独立所有
- 決定: save_domainはwriter取得/pool受理後に2枠のmonitorへOperationを移し、actual TargetEffect/cleanup/resultをDomainSaveで返す。monitorがcaller channelと独立してcommit/cleanup/leaseを回収し、shutdownのin_flightにmonitor枠も含める。Auth等の既存work契約は変えない。
- 実効果: 置換済みならcleanupエラーでもHubは現在Sourceへ反映してからエラーを返す。保存前/不明の失敗はfaultし古い権限で動かし続けない。T4で全kindのHub反映/rollbackを完成し、03がknown-IDへ実効果を記録する。
- 検証: actual rename後にprivate temporaryへforeign entryを足してcleanup失敗、caller drop、commit中deadline、expected違い、monitor容量を実検証。testのみTokio test-utilをdev dependencyに有効化（同じ固定version、lock変更無し）。初回deriveClone配置/未有効test-utilのcompile失敗rawを保存し修正。追加探索0。

- D3修正（taskcheck R1 must1）: Replaced+cleanup errorのfaultをreport送信前には行わず、HubはSource公開後にfaultする。reply receiver無しならmonitorがfaultし、受信後Hub workerを失った場合も既存State Guardがfaultする。実Hub/実Controller停止のinterleavingとactual foreign-entry cleanup失敗で変更前named FAILEDを保存（t3-before-fix-publication.log）。実extension lifecycleまでanchorを追加照合1（子累計1）。

## D4: terminalだけを所有し、保存公開後のcleanup errorで状態を巻き戻さない
- 決定: State slotsとadded launchをterminalだけにし、全pane予算は現在domainの総数を数える。remove/closeでappにslotが無くてもcleanup欠落とみなさず、実terminalの欠落は拒否する。terminal候補は一度filterした有界Vecをrun生成とlaunchで共有する。
- 実効果: Hub publishはDomainSaveと実Source公開の成否をPublicationへ分ける。公開後cleanup failureならslot/構造を実documentへ反映してからerror、未公開だけrollbackする。新semantic操作/known-IDへの返却は03で接続する。
- 検証: actual private state restore→app端末API拒否/閉鎖/再起動、64appの予算、live terminal PID/runを保つapp閉鎖とview reanchor、trusted pure AppEdit→実State.apply_changeの無PTYを別々に確認。最後の単独State fixtureは03の公開app admission/APIの代わりではない。追加探索0。

## D5: Sourceのcurrent document/revisionを同じRW lockで所有
- 決定: Source currentはDocumentState(document Arc,revision)でinitial1、安全整数上限までchecked increment。current_with_revisionは同一readで二値を返し、with_versionはexpected Arc/revision/publishingを同じguardで照合する。revisionはConnectionGrantではなく03が実grantと併用する。通常displayのwith_current/既存watchとRegistry先行→Doc後→guard外通知を保持する。
- 枯渇: prepare_publishとpublish両方で次revisionを検査し、枯渇時は保存/Registry公開前に拒否。新プロセスでrevision再開しても古い接続許可を再利用しない（03担当）。
- metadata: explicit project_dir/content/実anchorだけのview instanceをscopeへ公開し、display workspace guardも同じcurrent projectを使う。old cwd/shell pane aliasは追加しない。現在author ID/targetmetadataの既存camel fieldは現在契約のまま。
- 検証: coherent version/old・捏造・publication中拒否/枯渇、2paneのview anchor分離、実admitted Authorityのproject変更とwatch前失効、実display author/project bindingを確認。6single-policy negatives指定FAILED/exact復元。追加探索0。

## D6: Vue current DTOと端末対象を更新し、未提供appを端末で隠さない
- 決定: strict content/project/views/instance ID・key/anchor/配置/予算を現在型としてparseする。App.vueはreal visible全paneをDisplayClientへ、terminalだけをClientへ渡す。Clientもknown appの端末購読を拒否し、PaneViewは旧terminal statusが残ってもappにTerminalPaneをmountしない。完成main/追加viewのcurrent宣言表示は05へ残し、現段階はアプリ表示未提供を明示する。明示的に新しい端末を分割する際だけworkspace.cwdと入力フォームのshell既定を使い、appの偽shellにはしない。
- 検証: Vue pure267、actual browser5回帰+new app restore1+real SFC/fake transport new stale-status1=7unique。private current stateのseedは当該試験server停止中だけ、actual browser DOM/requests/framesで無terminal/無購読/無入力を判定し、fixture testをactual native app providerと呼ばない。
- negative: 5single-policy guardで指定FAILED/actual transform、App visible filterは実web build→release embedded server build→actual browserで失敗、source/dist exact復元→positive release再build。初回grepの^指定はfull test名に一致せずNo tests found、検出成功に含めずraw保存し、取り直した実FAILEDだけを採用した。
- fixture追従: 新testのW import漏れ1と、既存Rust ext snapshot期待値の旧pane fields1のraw失敗を保存し修正。server lib初回123pass/1fixture fail後、その1件だけ再pass。test-only修正なので123を再利用しserver124uniqueと数える（全体を二重実行しない）。追加探索0（子累計1）。
