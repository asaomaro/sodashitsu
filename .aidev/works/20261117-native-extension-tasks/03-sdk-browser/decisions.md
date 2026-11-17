# 判断記録

## D1: 親の受入基準の参照元を明記する
tasks doccheck R1 should1はAC番号の出所が文書内で辿れない点。AC本文を複製せず、親requirementsの完了条件/相互作用節、designの対応節とresearch A6への明示参照を先頭へ足した。report後の最小修正でscope/依存/AC対応は変更しない。

## D2: typed helperの入力と応答を現在契約へ固定する
RustはCore DTOを再exportし、private IO/AuthorityをSDKへ公開しない。準備入力はCoreのencoded budget検査も通し、StatusはCoreの32KiB strict replyを使う。prepareのkind/pathとknown IDの応答を照合し、未告知methodは送信前Unsupported。OutcomeUnknownを成功や再送へ変換しない。actual SDK/GUI結合はT4/親に残す。
