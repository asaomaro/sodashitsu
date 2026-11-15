# 調査: native拡張state

## root一次確認 / 実装アンカー
- A1: src/state.rs全体。DisabledKeys Vec<Utf16String>、旧version float比較、Fields last-wins、配列重複の黙示dedup、任意文字列key。plan_setは既知user保持、未知project保持、超過時に古い未知projectを除去。通常のretention目的は維持できる。
- A2: src/store/state.rs全体とstore/mod.rs StoreError/utf8を確認。missing空、corruptはloadFailだがwrite時に空へ修復、shared utf8はBOMを除去する。stateだけstrict std::str::from_utf8へ変更し、既存corruptは固定StateInvalidで書換拒否する。writer gate/operation/atomic/commitは維持。
- A3: 全cratesでparse_state_json/DisabledKeys/set_disabled/StateLoadをrg照合。controller actions既知key生成、reconcile新規/起動直前判定、tests state/state_store/controller_files、examples config_smokeが型consumer。controller_runtimeの無効化/保存/取消はString controller API経由で実行。
- A4: lib.rs stateはconfig feature下だが直接使うのは標準JSONだけ。json featureへ分離可能。Cargo例宣言とscripts/smoke/config.ymlにはproduction state入口がまだない。
- A5: controller/model ROOTS_MAX=32、config schema各scope最大16件。現在のknown key集合は最大16*(32+1)=528。native APIは有限known1024で余裕を持たせ、desiredの上限が増える際には一緒に見直す。instance_keyはuser:idまたはproject:64桁小文字SHA256:id、config idはASCII小文字/数字で始まる1–64文字の小文字/数字/_/-。最長key137bytes。
- A6: tests/state.rsとstate_store.rsは旧shared config-approval.jsonのstate oracle。native手製試験へ置換し、controller_filesの通常state失敗/起動再確認とwriter取消試験は保持。shared fixtureの他部分はconfig/approvalがまだ使うのでこのleafで削除しない。

## 実現性 / designへ
独立state境界を全consumer込みで切替可能。String keyのみで旧型bridge不要。標準JSON生成前制限input128KiB/depth3/nodes259で単一current envelopeを検査し、未知shape/版/duplicateは拒否。通常missing/save/restoreと有界retentionは保持、不正既存記録の自動再生成だけを廃止する。全製品/他OS/正式性能は後続。
