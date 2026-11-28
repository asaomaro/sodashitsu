# 決定記録

## D1: 実Kitty画像CLIの利用をローカル/SSH通常Webと固定run専用窓の一つのworkで受け入れる

- 背景: 全Rust移行の継続指示、細かく分けず利用者の一連操作を単位にする既存方針に従う。既存PNG配信と描画を再利用する表示先を別workへ切らない。
- 決定: full/autonomousで約3task。実Chafaで必要な直接転送/表示を原典と照合し、上流Sol medium、実装/検証と内部点検Terra medium、rootが一次照合・承認/状態記録を担当する。
- 理由: APC・分割入力・画像資源と既存VT、Web/専用窓の受入に状態と公開挙動の変更がありlightではない。全Kitty/他方式/他OSを推測で支持範囲へ入れない。
- 影響: 前workの固定iTerm2 PNGは通常機能として維持、no migration/compat。各task local commit、全移行完了までpushせず、leaf deliver後も続ける。
