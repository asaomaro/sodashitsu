# 設計 · CLIの現在の担当・利用量・サブエージェント

[調査A2](research.md#a2--現行の読取りapi) の3経路を `sodactl agent get|usage|subagents --workspace UUID --pane UUID --run UUID --url URL [--ca-file ABS]` から一度だけ呼ぶ。認証環境変数、URLとCA、認証エラー、no proxy、リダイレクトと再試行の停止は [調査A3](research.md#a3--候補のcliと検証) の既存CLI部品を使う。結果は標準出力へ改行付きの現行JSONを1件返す。失敗時は既存のJSONエラーをstderrに出し、コード0は成功、1は接続・応答・対象等の失敗、2は引数、3は認証拒否。

観測は既存 `agent_observation::Request` と `Reply` で検証する。利用量・サブエージェントは各APIのバイト上限と厳密なJSON解析を使い、version、正確な対象と必須の結果形状を照合する。どの経路でも指定と応答のIDが三つとも一致することを確認する。認証・標準出力・観測内容を独自に保存しない。

AC1は固定の3入口を実サーバーの実PTYと比較し、AC2は不正な入力・誤った応答・認証・別runを、AC3は [調査A3](research.md#a3--候補のcliと検証) の本物の実行と報告経路を確認する。
