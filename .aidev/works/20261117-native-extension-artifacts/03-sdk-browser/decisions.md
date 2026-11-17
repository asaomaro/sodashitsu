# 決定記録

## D1: 同じcurrent DTOと通常callを公開する
SDK RustはCoreのstrict Open/Stampを再利用しtyped Referenceを追加、Nodeは同じshapeとexact BigIntStats helperを追加する。Referenceは通常診断でtoken/pathを出さず明示pathだけをUIへ渡す。未知結果の自動retry無し。

## D2: SDK module依存をパッケージ試験fixtureへ含める
index.mjsの追加exportに伴い既存の二つのSDK module列挙fixtureも更新する。アンカー外の探索1件。通常パッケージ動作の検証であり互換処理ではない。
