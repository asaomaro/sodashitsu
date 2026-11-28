# 決定記録

## D1: 実Kitty画像CLIの利用をローカル/SSH通常Webと固定run専用窓の一つのworkで受け入れる

- 背景: 全Rust移行の継続指示、細かく分けず利用者の一連操作を単位にする既存方針に従う。既存PNG配信と描画を再利用する表示先を別workへ切らない。
- 決定: full/autonomousで約3task。実Chafaで必要な直接転送/表示を原典と照合し、上流Sol medium、実装/検証と内部点検Terra medium、rootが一次照合・承認/状態記録を担当する。
- 理由: APC・分割入力・画像資源と既存VT、Web/専用窓の受入に状態と公開挙動の変更がありlightではない。全Kitty/他方式/他OSを推測で支持範囲へ入れない。
- 影響: 前workの固定iTerm2 PNGは通常機能として維持、no migration/compat。各task local commit、全移行完了までpushせず、leaf deliver後も続ける。

## D2: 未完画像の期限と同期描画の不確定を分離する

- 背景: design開始時のroot追加読解で、ownerのnext_deadline判定が単なるwaitでなくgraph/入力/画面判定に使われると分かった（research追記）。
- 決定: 既存syncの意味を維持し、画像保留の回収は別の期限/cleanupとして同じowner待機で駆動する。観測clientの切断と、Bの有効なPTY runが所有する転送を混同しない。
- 理由: 通常端末の操作と有効なrunを画像の未完だけで止めず、画像無しでは新しいtimer/pollを作らないため。
- 影響: designとarchitectureでVTE/Term/LiveSession/ownerの期限・EOFの責務を明示する。researchの当初索引を設計時に補足し、既存codeの意味を優先する。

## D3: design単独で画像転送の所有対象を定義する

- 背景: design独立doccheck R1でBが未定義のままPTY所有・現行セルを記していたと1件指摘。
- 決定: 冒頭にA/Bの呼び名と、画像を出力した現在pane/runのPTYが所有する共通規則を定義する。
- 影響: ローカル・SSH・専用窓の所有は変えず、別文書を読まないdesign単独でも対象を特定できるようにする。

- D3再点検補足: design R2では一般的な再購読表の参照元にもBを使っていたと1件指摘。rootは「そのrunを所有する端末の現行画像セル」と「画像を出力したpane/runのPTY」へ該当2箇所を直接訂正した。doccheck R1/R2は各1件で記録を維持し、規定2roundの上限に従いR3を増やさない。残す仕様の疑問はないが、この文言修正の内部整合はarchitectureと最後のreviewでも確認する。

## D4: 画像期限は既存ParserによるG認識時から数える

- 背景: T1の静的確認で同期描画のrawバッファ再生と画像開始の時刻を区別する必要が判明。Sol mediumの内部調査をrootが `third_party/vte/src/ansi.rs::{advance,advance_sync,advance_sync_csi,stop_sync_internal}` と `crates/terminal/src/lib.rs::advance_input` の実物で照合した。同期の150msは正確なBSUで更新でき、保持時間の絶対上限ではない。各BSUもバッファに加わり、既存2MiB閾値では強制再生される。
- 決定: 10秒はGを既存Parserが認識してTermへ渡した時から固定する。未解析の同期rawには既存同期資源を適用し、既開始画像の期限は同期の保持や継続再生で延長しない。
- 理由 / 代替案: 画像資源の有界所有に必要な時刻を明確化する。受信時刻をraw区間へ関連付けて再生へ移送する仕組みや二重lexerは追加せず、既存VT順・no_std・同期描画を維持する。
- 影響: design/architectureの認識時刻を明記。T1で同期中は未認識Gに画像期限が無いこと、再生時の開始、既開始転送の期限後継続拒否と回復、EOFの完全画像反映と未完回収を確認する。T3の通常実Chafa受け入れは変更しない。調査メモは `.git/aidev-notification-fixtures/kitty-cli-primary/sync-deadline-decision.md`。

## D5: Kitty本文の未使用pad bitだけを許容し、文字とpaddingの検査を維持する

- 背景: T1の実Chafa採取テストで画像が不採用になった。単純な正規Base64ケースは通過。rootの追加一次照合とSol mediumの内部設定検討で、実CLIの非canonical pad bitとRust decoderの既定検査が原因と確認した（research追記）。
- 決定: Kitty直接RGBA本文に限り、標準alphabet・4倍数長・正確なpaddingを保ったまま未使用末尾bitの非0を受ける。受信rawをそのままPNGへ変換し、元PNGの意図した画素の補正やCLI/version判定を追加しない。
- 理由 / 代替案: RFCのdecoder選択範囲で実CLI受け入れを満たす。旧JSのquirkや移行処理ではなく、今回の入力契約を明確化する。Base64全体の寛容化やChafaの出力の書き換えは行わない。
- 影響: designの「厳密」を具体化し、T1のdecode1箇所と小さな検証を追加。初回候補の固定binary/red採取を保存して正負を対応させ、修正差分を独立再点検する。T3配布候補は修正後のソースから構築する。

## D6: vendor単体試験の既存fixture初期化だけを追従する

- 背景: T1のkernel単体試験のbuildで `term/cell/storage.rs:305` の既存 `CellExtra` initializerが既存 `inline_image` fieldを欠きE0063になった。rootは `cell.rs::CellExtra` と `storage.rs::tests::extra` の実物で、製品変更でなくtestの追従漏れと確認した。
- 決定: 実物の当該test initializerだけに `inline_image: None` を足し、kernel単体試験を実行する。独自scratch sourceのfixtureだけを直して合格としない。元のbuild失敗ログを残す。
- 理由 / 代替案: 今回必要なkernel単体検証を直接実行できるようにする最小修正。製品のセル所有やunsafe実装を変更しない。
- 影響: T1対象にtest helperを1箇所追加。T1の独立点検は既に規定2roundを終えたため追加roundを作らず、rootの静的確認とwork全体のcross/fresh finalでこのtest差分も点検する。製品変更でないため本件だけの負対照buildは行わない。
