# 決定記録

## D1: native trustを直接結線に先行する恒久的coreとして実装
- 背景: 旧config/approval/IO/起動の一括変更は大きい。native registration coreは完了済み。
- 決定: 新coreはnative registrationだけを使い、旧型へのbridgeなし。次workで全consumer直接切替・旧module削除。
- 影響: このleafでも親T2は未完了。途中pushなし、次へ継続。

## D2: 単一decisionと上限超過の明示拒否
- 背景: 旧lookupはapprovedをdeniedより先に照合し、旧Deny計画もapprovedを保持するため同digestでの拒否が反映されない。旧retentionには時刻文字列の並び替えが必要。
- 決定: 最新の明示操作を単一approved/denied decisionとして保持。数値時刻は記録用で権限の優先順位に使わない。records上限で他の承認を自動間引きせず変更を明示拒否。
- 理由 / 代替案: 拒否の意味を明確にし、時計逆行や履歴整理で他の権限を隠れて変えない。
- 影響: current formatだけを扱い、旧保存互換やICU並びを不要にする。previous snapshotは表示資料として権限と分離。

## D3: T3は後続工程で消化
- 決定: coding承認tasks_done=2、外部smoke/fresh final/local deliverはtest/review/deliverで実施。

## D4: 過去digestの説明を明示decision置換後へ限定
- 背景: design doccheck R1 should1。lookupだけでは状態を変えないので、A承認のままBをlookupしAへ戻す場合は既存A承認が有効。
- 決定: previousが権限を与えない保証はDeny/別Entry Approveでdecisionを置換した後へ限定し、非変異lookupの正常挙動も明文化。
- 影響: 2つの履歴を別々に手製試験で検証。
