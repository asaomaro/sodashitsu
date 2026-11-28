# 判断記録

## D1 · 本文の閲覧から選択・コピーと通常入力へ戻る利用経路をまとめる

- 背景: 親計画に本文scrollbackが残り、現物でもscreen::viewportが履歴を除外し、copy/マウスの入口がない。前workの登録SSH先切替はbced4160でdeliver済み。
- 決定: キーのcopyモード、検索・選択、本文のホイール/ドラッグ/scrollbar、現在runへの復帰を一つのfull/autonomous workで扱う。利用者の全移行継続と細かすぎない利用単位の指示に基づき、追加の人間確認は挟まない。
- 理由: セルと行の閲覧位置、選択、マウス、画像のviewportと入力所有が同じ利用経路を支える。個々を別workへ分割すると結合や独立レビューを繰り返す。上流Sol medium、実装・検証・内部点検Terra medium、タスク単位のローカルコミットと途中push無しを継続する。
- 影響: rootが固定TSのCopyMode/CopyTarget/bufferText/mouse/scrollbarと現行Rustのscreen/projection/input/interactive/TTYを直接読む。rootが外部一次照合と実行を所有し、全ソース凍結前にCargo/製品を起動しない。通常TUIの機器/入力境界は前workを再利用する。charterとbacklog出典はない。

## 要件点検R1の追補

Sol mediumのshould3件に対応し、ページ/履歴両端/行選択/scrollbarをACへ明記した。キーのcopyモードとマウス起点の履歴閲覧を同じ閲覧所有とし、アプリのマウス要求が変わっても明示終了まで過去行の座標を渡さない。末尾への移動だけでは解禁しない。明示終了から最新描画/ACKまでの入力不達もACへ明記した。利用範囲は増やさず、既存の所有規則を実観測可能にした。
