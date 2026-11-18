# 検証記録

## T1 HTTP入出力

共通RustプロトコルはJSON有効27件、無効5件が通過した。三つのactionの必須項目、明示nullとCASの完全UUID、重複・余分・末尾・1KiB超、現行固定に限る対象workspaceと公開範囲を検証した。
