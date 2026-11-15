# 決定記録

## D1: 端末整理は幅の独立seamからfull/autonomousで進める
- 背景: 旧幅table/hookと選択は文字幅に閉じ、query/state/parser quirkの全撤去はさらに大きい。
- 決定: まずnative既定幅へ統一し、producer/consumer/probeを同時直接更新。compactCellと通常機能は維持し、残るquirkは次leaf。
- 理由 / 代替案: 旧形式へのalias/adapterを作らずレビュー可能な範囲に分割。単に互換flagをfalseにするだけで旧fileを残さない。
- 影響: 親T3は本leafだけでは完了しない。途中pushなし。

## D2: probe現行形式を直接更新しT3は後続工程で消化
- 背景: old Rust probeは幅引数とschema1を公開するが、利用者は互換を不要と指定。
- 決定: producer/validator/paired consumerをschema2+native2引数へ同時変更。Node参考幅だけ別途選択しcandidateへ渡さない。codingはT1/T2で承認、T3はtest/review/deliver。
- 理由 / 代替案: 旧binaryの受入fallbackを作らない。過去測定は履歴に残す。
- 影響: 新規構造/所有/IOはなくarchitecture省略。正式性能/全端末整理は親未完了。
