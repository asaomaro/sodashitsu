# 決定記録

## D1: 遠隔Gitの閲覧を一つの利用単位で進める

- 背景: 移行全体の自律継続、利用単位での分割、モデルの使い分けとローカルコミットを利用者が指示済み。直前のterminal-file-linksは0eb42332でdeliverした。
- 決定: full/autonomousで、選択SSH先のGitを点検して端末へ戻る操作を扱う。既存ローカルGitのproducer/画面、既存OpenSSH/muxを再利用し、B認可・中継・Vue・配布確認の約4タスクを一workへまとめる。正式なtask構成はdesign後に確定する。
- 理由・代替案: 親T13.03の明示残作業であり、現コードでも通常Webのbridge Gitが拒否されている。別のGit実行基盤やSSH部品は不要。共有の認証・接続・取消境界があるためlightにはしない。利用者の事前指示に従い確認を挟まず進める。
- 影響: researchで既存境界と操作規範を確認する。上流Sol medium、実装/試験/内部点検Terra medium、rootが一次照合・承認・状態更新。新規利用向けのみ、移行/互換処理を追加しない。

## D2: 設計の所有境界を確認してから四タスクへ分解する

- 背景: researchとdesignで、Bのcaller/terminal actor、Aのobserverと物理チャネル、Webの表示対象の三つの所有を結ぶ必要があると確認した。designの独立点検第1回は期限の出典不足1件、第2回で出典追記を確認して0件。
- 決定: 新しい基盤を作らず既存構造を使うが、内部owner型と取消の状態遷移を扱うため短いarchitecture工程を挟む。Gitを読むBの各要求内のPJ epoch、受信したWeb更新と再確認の対象を保証範囲とし、観測区間外の不可視ABAや要求間のinode連続性を証明する新しいwireを追加しない。通常ローカルと同じ公開契約を維持する。
- 理由・代替案: 単に複数ファイルを触るからではなく、正常なHalfCloseを維持して完全CloseだけをGitの取消へ結ぶ責務を明示するため。Aのreply dropで既に起動した後始末を失わないことと、Bの実子回収までの枠を構造で確認する。実muxでの動作は未検証としてT2冒頭で確認する。
- 影響: 上位の利用単位は変えず、B読取り・中継・画面・配布受入の四タスクで進める。全体67項目の判定はこの文書工程で変更しない。

## D3: 構造設計の最終二箇所も独立点検する

- 背景: architecture第1回の点検開始後、作者が冒頭のリンク表現とT2冒頭の実mux確認条件を明確化した。仕様・型・所有境界の変更はないが、点検対象と最終版が完全には同一でなかった。
- 決定: 最終版SHA256 `bdf303081d11e73fb92df50bf3e898c1edbaab19f7758af34a029c1c4fac5b21` を凍結し、第2回で二箇所と修正由来の整合性を確認した。結果0件。後続の文書点検は作者の完了報告を待ってから開始する。
- 影響: architecture本文の追加修正や新しいタスクは不要。二回の実際の点検をCLI履歴に残し、実装開始条件を変えない。

## D4: T1の実actorとHTTPの試験を同じ利用タスクへ含める

- 背景: 実actor fixtureはbridgeのservice_tests配下にあり、broker/HTTPの当初の対象だけでは実接続の所有を検証できなかった。Bの私用OwnerだけでなくHTTP grant/preflightも通す必要がある。
- 決定: T1にmod.rsの再export、service_testsのmodule宣言とGit試験を含めた。実Git/HTTP、接続失効中の実子と二枠、resume、PJ変更・他runtimeまで同じtaskで検証した。最終binaryの関連成功は重複を除いて51件。独立taskcheckは0件。
- 理由・代替案: ローカルの既存試験の成功だけではBridge Ownerの新分岐を証明しない。型確認buildを正式検証とせず、追加した試験のHost不一致も生出力を保持して試験helperだけを是正した。
- 影響: 実actor fixtureと通常HTTP構成の追加探索をunplanned_lookupsの1事象とする。T2はhttp.rsの狭い再exportからT1のbody_limit/known_git_errorを使い、filesモジュール全体を公開しない。別workや追加の細かなtaskは作らない。

## D5: T2は同じ一タスクの中でRustとWeb transportを分担する

- 背景: T1はaee0b718へコミットした。T2のGit機能名・経路・所有境界は上流で確定しており、RustとWeb能力型の編集先は重ならない。
- 決定: Rustの既存bridge/relayと実mux検証を一人のTerra medium、Web machine-model/machine-scopeと直接unitを別のTerra mediumへ委譲する。CargoはRust担当一人、T2全体の独立点検・チェック・コミットはrootがまとめる。Web全体buildはT4へ集約する。
- 理由・代替案: 利用単位を小さなworkへ分けず、独立な編集範囲だけを並行させる。Bの実muxで停止中の子を観測するため、通常Git brokerへ一回のqueryだけが消費するtest専用Tool注入を最小追加する。製品のGit実行ロジックや共有二枠を変更しない。
- 影響: Webの対象unit20件は成功済みだが、T2のRust実mux・中継・取消の確認と一括独立点検が揃うまでT2は未完了とする。新しいtaskは追加しない。

## D6: 実muxで完全Closeの不足を確認しGit限定監視を採る

- 背景: baseline実行前の最初のbuildは終了コードを回収できず、正式根拠から除外した。exitファイルを残す再実行はexit0、新しいbaseline試験はexit101。正常HalfCloseと別チャネルのHTTP応答は通るが、完全Close後2秒内にGit子が回収されなかった。
- 決定: design/architectureの条件分岐に従い、Git四経路のB HTTPに既存peer_end wakerを使う完全Close監視を加える。incoming EOF/HalfCloseは終了条件に含めない。A側のobserver取消・退役の所有は別に実装・検証する。
- 理由・代替案: 物理actor全体の終了だけでは同じactor内の一チャネル取消を処理できず、通常read用wakerとの共有も避ける。原本の生出力とbaseline binaryを保存し、rootはOOM記録0を確認したが最初の停止原因は未確定のまま残す。
- 影響: 修正後の実mux試験と中継・既存機能の関連試験が通るまでT2は完了しない。型確認や不明なbuildを合格件数へ加えない。

## D7: 完全Closeの試験条件を修正して観測し直す

- 背景: 修正後の同mux試験も2秒内の子回収で失敗し、試験がshutdown（HalfClose）後に単にdropしていたと判明した。rootもMuxStream::Drop→Shared::drop_streamを直接読んで確認した。dropは正常な方向別終了と受信完了を待つため、完全取消を直ちに送る操作ではない。
- 決定: 実際のA取消と同じabort_unsent→dropで完全Closeを送る試験へ直し、Git限定watcherの有無を実productionで再測定する。D6の最初の2秒失敗は完全Closeの負対照から除外し、生出力と誤った前提の履歴として保持する。監視が必要かの結論をこの無効な試験から出さない。
- 理由・代替案: 正常HalfCloseを取消へ変えると通常HTTPの動作を壊す。対象を正しく取消する試験を使い、不要なら監視追加を撤回し、必要なら同じ修正済み試験で不具合と修正を証明する。
- 影響: T2は未完了。先行Git範囲は67 pass / 1 fail / 1 ignoredで、失敗はこの不十分な取消試験。修正済み試験と最終sourceはcross/fresh finalの対象にし、T2 taskcheck上限2回を超えて点検を反復しない。

## D8: 正しい完全取消では既存IOが子を回収するため監視追加を撤回する

- 背景: abort_unsent→dropを使い、追加watcherを無効にした実production baselineで試験がexit0（0.14秒）。正常HalfClose、実子回収・共有枠復帰、同じactorの別チャネル継続を確認した。
- 決定: design/architectureの「既存IOだけでは保証できない場合に限り監視追加」という条件に該当しないため、CloseObserverとGit HTTP専用selectを撤去する。BのGit認可・既存IOと、Aのobserver取消・OPEN所有の修正を使う。
- 理由・代替案: 不正確な試験に合わせて本体の終了処理を増やさない。D6の当初判断はD7の検証修正を経て撤回し、不要なwaker/監視の構造を残さない。
- 影響: 最終候補で修正済み同試験を再確認し、撤去を含む差分はcross/fresh finalへ渡す。T2独立点検の上限2回は維持する。既存MCPの1 ignored（現行sodactl実行ファイルが必要）はT4配布build後の関連検証へ引き継ぐ。

## D9: codingの追加探索はT2まで二事象

- T1は実actor fixtureと通常HTTP routerの構成確認で1件。T2はShared::drop_streamとabort_unsentの意味の再読で1件。合計2件。
- 通常のアンカー内読解、test専用補助の実装、Cargo待機・終了コードの回収は追加探索として水増ししない。後続タスクで新しいアンカー不足がなければcoding承認はunplanned_lookups=2とする。

## D10: 再接続後のGit機能広告は現在のbindingから画面へ渡す

- 背景: T3のroot確認で、WorkspaceSessionの初期値固定だけでなく、Appが初回のtransport.identity.capabilitiesを渡していたことを発見した。同一realmの再接続ではidentityとWorkspaceSessionを維持するため、子のcomputed化だけでは更新されない。
- 決定: 現在のbindingから能力を読むreadonly getterをMachineTransportに追加する。Appは既存のscope/controller照合に成功した採用・rebindでgetterからreactive refへ反映し、local復帰で消去する。同connectionのscopeが採用されなければ広告も変更しない。realm identityとRemoteViewのobject identityは維持する。
- 影響: T3対象にAppとgetter・unitを追加。同じApp/WorkspaceSessionを通す隔離DOM試験と旧App sourceの負対照で確認する。実SSH/PTYの再接続はT4。アンカー外のAppへの能力受渡しの探索を1件加え、codingのunplanned_lookupsは現在合計3件。fixtureの返信shape修正はこの探索内の検証作業であり別件に数えない。

## D11: 初回の一時中断でも既存の機能クライアントを初期化する

- T4の固定配布物によるmachine-workspace回帰で、B選択後のファイル入口が消えるtimeoutを検出した。rootもAppのnew transport→suspend→capabilities採取と、WorkspaceSessionのfiles/work/agents/questions setup定数を直読して確認した。T3の変更による退行であり、既存試験の誤りと扱わない。
- 新規transportの受理直後にgetterから初期capabilitiesを採取し、その後のcurrentScope判定・suspendを経て初期化へ渡す。Gitは既存ready/current bindingの検査で操作を遮断し、成功したrebindでは現在getterから更新する。全クライアントの動的再構築へ広げず、元の初期化と所有境界を保持する。
- T3のtaskcheckはR2上限に達しているためR3を追加しない。この修正と新たな初期中断DOM負対照をcross/fresh finalへ含める。配布asset/binaryは保存済み旧候補と分けて固定し直す。Rustロジック・CLIは変更しないため、成立済みの同じRust/TUI検証はコード対応を確認して再利用する。
- local git-integrationの別失敗は`getByRole('status')`が接続表示と転送上限表示の2件を拾うstrict locator衝突。接続表示`.connection`へ試験だけ訂正し、失敗した利用シナリオを再実行する。

## D12: ローカル履歴を保ったまま着地し、次の利用単位へ進む

- ユーザーの既存指示に従いT1 aee0b718、T2 c89f4d18、T3 c6d73f35、T4 2c94f8b5をlocal commitとして保持する。履歴改変・途中push/PRは行わず、全移行完了時に履歴をそのままpushする。tracker noneかつこのworkにbacklog刻印はなく、Git範囲を親台帳と進捗記録へ同期する。
- 粗い全体集計は45/67、19部分受入・3未受入を維持。既存受入T8.04のLinux SSH Web利用を広げたが、他OSや他の未完領域を完了扱いにしない。
- 最終点検は通算must0/should0/nit1、未解消0。複数ownerの制御フローを説明するwalkthrough.mdを追加し、文書nit修正後もproduct/assets/binaryは変更しない。固定commit外部smoke用worktreeは保全する。次は既存セル指定PNGをSSH先Webで読み同じ端末へ戻る一連操作を、約4taskのfull/autonomous workとして進める。
