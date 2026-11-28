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
