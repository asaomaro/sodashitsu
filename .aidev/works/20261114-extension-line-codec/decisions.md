# 判断の記録

- D1: 全体W2aの行codecだけを独立workにする。process host/承認/逆圧を同時に実装しない。
- D2: 基点はfeature/binary-frame-compatの6eecc0b。remoteなし、既存作業branchをmainへ自動mergeせず、feature/extension-line-codecを積む。
- D3: 同じ利用者回答により全体D9の計画停止方針も今回の差分へ反映し、最終reviewで整合を確認する。過去のdecisions/researchは履歴なので書き換えない。

- D4: T3の実検証/最終reviewはtest/review工程で消化。script/docs実装完了としてT3をチェックし、検証済みとは混同しない。
- D5: 新しいline-inspect入口をsmokeCommandsの2本目へ追加。以前のframe smokeを維持し、各release入口を実起動する。

- D6: 原典2ファイルのhashと参照repoのclean tracked状態を最終確認。計画停止方針は記録だけで、live server/stateは変更しない。
- D7: autonomous指示の範囲で本作業の新規成果物をstageし、feature/extension-line-codecへcommit。人間review未実施、remoteなしなので公開/PR/mergeは実施しない。
