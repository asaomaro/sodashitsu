# 調査: native登録model

## root一次確認 / 実装アンカー
- A1: 旧src/config/mod.rs/schema.rs（Entry/TabView/ViewDefinition/entry/views/tab_view/parse）を直読。id/description/enabled/allow/onUnresponsive/user cwd、主画面と追加ビューは通常機能。旧command/UTF16/Fields/Zod診断/BOM/Unicode表を新coreの依存にする必要はない。
- A2: 固定参照docs/extensions.md:279とpackages/protocol/src/extension.tsのtabView定義をroot確認。tabViewはタブ作成時の主画面、viewsは通常端末タブにも足せる追加ビューで、単なる旧aliasではない。新native main_viewとviewsとして両方の機能を表す。主画面はdisplay/mobileDisplay/terminalDisplay/requiresProject、追加はplacements/targets/terminal/assistant/requiresProjectを持つ（旧schemaのview関数で確認）。
- A3: src/launch.rs prepare_native/prepare_javascript/prepare_legacyとcontroller/runtime.rs Executable/Options/prepareを直読。native program/argvとNode script/args/nodeは既に独立の通常処理。旧default Legacyは/bin/sh -c commandであり、consumer結線時に新executionへ直接切替・削除する。新coreはこれを呼ばない。
- A4: 旧approval.rs EntrySnapshot/entry_digest/Recordとstore/approval.rs Mutationを直読。旧config型/UTF16時刻が連鎖するため、native registration core→native approval core→Store/controller直接切替の別workで進める。旧型に変換して既存Storeへ流すadapterは作らない。
- A5: host Cargo/libとprotocol::jsonをroot確認。新registration featureをjson+optional serdeへ結び、既存old configとは独立公開できる。native parserは標準Valueで生成前予算を持ち、private wire型をfrom_valueしてvalidateすれば公開validated型のDeserializeによるbypassを防げる。
- A6: current scripts/smoke/.aidev/config.ymlはnative8入口。既存Entry/typed callの利用先は旧config/approval/store/controller/tests/examplesで、新coreはまだ結線しない。root全consumer compileで既存buildを確認し、production core入口を追加する。

## 制約 / designへ
新configは単一schema_version形、Execution native/Javascriptを明示。絶対pathは実行先OSの標準Pathで検証し、path存在/信頼/承認はIO結線後に再確認。恒久的coreのprivate不変条件・予算と実行権限を分ける。通常optional/defaultは使うが旧command/tabView/旧保存shapeの救済はしない。Native実argvは必要なら/bin/shを明示指定でき、暗黙shell解釈は導入しない。
