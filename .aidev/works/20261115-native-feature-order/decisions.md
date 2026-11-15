# 判断の記録

## D1: lightで計画上の逆依存を整理
背景: T6の全UI完成の一部がT8のAPIを必要とし、T7/T8がT6待ちになっていた。決定: 実装済み基盤T6(N3a)と未完了UI仕上げT13(N3b)へ分離し、後者を後続完成ゲートへ残す。理由・代替案: 実装済みを待ち直さず、残scopeも削らない。runtime/API/schema/外部依存は変えず既存3文書だけなのでlight/autonomous。影響: Userの全task継続/各task local commit/最後のみpushを適用。旧形式reader/移行処理は追加しない。charterなし。全testの重複を避け、文書検査と外部server起動1smokeを採用する。

## D2: desktop/mediaもUIのproviderとして先行
背景: 親T10はnative window/media/Pythonを担う。T10を全Vue完成待ちにすると、そのOS/media連携UIを完成できない逆依存が残る。決定: T10はT6基盤/T8 API後に実装し、T13はT8/T9/T10後の全Vue仕上げへ置く。理由・代替案: WebView土台はT6で既に存在し、OS/CLI側の完成とVueの全機能受入を混同しない。影響: designの「T10もT13を待つ」を補正し、T11/T12だけ全UI完成T13を最終前提とする。scope/17AC/製品コードは不変更。

## D3: local deliver後はT7へ継続
背景: 文書/差分5検査・committed外部server1smoke・fresh final0を確認。決定: 基盤T6完了と未完了T13を明示したままlocal deliverし、次のT7拡張runtimeへ進む。理由: userの全task自律継続と最後のみ履歴維持pushを適用。影響: 変更既存3文書、runtime/17ACは不変更。scope統計は.aidev除外のpublic docs1file。途中push/PRなし、remoteなし。
