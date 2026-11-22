# 判断記録 · Linux端末入力

- Linuxで指定した認証済みペインへの入力を先に受け入れる。既存の閲覧入口は維持し、操作用の起動を明示する。OSのIME、複数ペイン、再接続と画像は後続の範囲に残す。 [要件](requirements.md)
- 固定版の入力デコード、ペースト改行、内側のカーソルモードと終了キーを参照する。現在のRustの `pane_input` を使い、テキストペーストは境界を同じ一要求に入れる。 [調査](research.md) [設計](design.md)

## デバッグ D1: logic / retry（review round 1・2026-11-22T15:51:06Z）
- 根本原因: The delayed CSI branch classified empty or unverified parameters as terminal responses and skipped newly typed bytes
- 修正方針: Distinguish recognized CSI replies from invalid or unknown CSI candidates before resolving stale Escape
- 確認方法: Check every lowercase bracket prefix, ordinary numeric and private-looking text, actual CSI response and paste split points through both PTYs
- 確度: high
- 次の行動: retry

## デバッグ D2: review の原因究明を省いた（2026-11-22T15:55:27Z）
- 背景: review の差し戻しが 4 回（上限 3）。
- 決定: 原因究明（aidev debug start）の委譲を省いた。
- 理由: 新しい退行の根因は独立レビューと赤試験で特定済み。曖昧なESCの分岐が既存の文字列応答認識を迂回するため、同じ認識を呼ぶよう修正する。

## デバッグ D3: review の原因究明を省いた（2026-11-22T16:00:57Z）
- 背景: review の差し戻しが 5 回（上限 3）。
- 決定: 原因究明（aidev debug start）の委譲を省いた。
- 理由: 応答の完結前に有界でない破棄状態へ移る根因を独立レビューと赤試験で特定済み。有界な候補待機と不成立時の再読を新しい実装担当に委ねる。
