# レビューガイド: native登録core

恒久的な標準JSONの登録modelを旧config/approval/launchとは独立に追加した。旧型変換・aliases・shell解釈はなく、旧利用側の切替はnative承認coreの後に行う。

- registration/mod.rsのEntry::finish/Document::parseがscope・全field・重複・件数とcanonical出力の予算を検査する。
- wire.rsのprivate Serde型がstrict shapeと通常defaultを扱う。公開Entry/DocumentにDeserializeを実装せず、wireは外部から構築・変更できない。
- Executionとviewのデータをpublicにしても、Entryのgetterは共有参照だけ。外部で作った値をEntryへ戻すには検証を通す。Entry::from_valueも入力のnative構造/byte制限とfinishを通る。
- argsはliteral argv、Node script/native programを明示し、絶対pathの存在・権限・承認はここで判断しない。
- Optionのmissing/nullだけをNoneへ揃え、canonicalでnullにする。他のdefaultはmissingだけ、明示null拒否。空descriptionは保持する。
- main_viewと追加viewsは通常機能として別々に維持。新登録schemaに旧tabView/command/terminal:{format}の救済を作らない。

defaultによるoutput膨張試験は入力64KiB内・各Entry有効・expanded全体64KiB超の前提を明示。native10/compile-fail2、静的検証、productionと外部9入口smoke成功。旧config/承認/起動/UTF16/raw_jsonは残っているため、親T2は閉じず直接切替を続ける。正式性能・製品統合は未完了。
