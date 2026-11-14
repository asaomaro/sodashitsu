# 判断の記録

- D1: 全体 work は未完了で維持し、独立配布可能な W1a を別 work とする。全体 deliver に依存すると循環するため、承認済み design と固定 source/fixture を直接入力にする。
- D2: Node→Rust 初回切替に依存しない純粋 codec のみ。開発用 inspect command を実装し、旧 sodactl の代替として配布済みとは表示しない。
- D3: Rust はこの環境で利用できた1.100.0を固定予定。rustup は既存toolchainを報告したため、新規インストールされたとは断定しない。PATH上で未検出だった状態とは区別する。

- D4: smokeCommand は文書用noneからscripts/smokeへ変更。最初のRust workに対応した実binaryのfile/hexを検証し、server導入時に拡張する。
- D5: T3の検証実行はtest工程で消化する。script/docs実装完了時にT3をチェックし、検証と最終独立reviewはtest/reviewの記録を必須にする。

- D6: archived Windows JSONはCRLFを含むため、.gitattributesで計測証拠のtext正規化を無効にした。indexのbytesと元ファイルの一致を確認。
- D7: 検証用worktreeはgit worktree add --detachのHEADへstaged patchを適用した隔離コピー。製品稼働state/参照repoは不変。smokeパスとpatch hashを保存した。

- D8: autonomous指示に従い、今回自ら作成した必要なuntracked成果物も明示してstageし、コミット前の追加確認は省略する。既存の無関係変更はない。remoteがないため新規公開先/PRは作らずfeature branchへのcommitで本workを着地する。

- D9: 初期計測証拠のCRLFは原データのbytesを保つ。git diff --checkがCRを末尾空白と判定したため、archiveパスにwhitespace=cr-at-eolを追加して検査も整合させた。製品ソースの改行規則は変更しない。
- D10: 全体設計の進行中checkpointはfeature/rust-migration-planの6243d1e。別work binary-frame-compatはそのcommitを基点にfeature/binary-frame-compatへ着地する。全体workのdeliverは承認していない。
