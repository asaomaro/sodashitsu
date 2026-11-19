# 調査 — 複合型のペイン内質問

## 確認した事実

- Node版の docs/sodactl.md「選ぶ以外の質問」と packages/protocol/src/ask.ts の normalize、rankOrder、rowPicks、checkAskAnswer に、初期文面と変更、全選択肢の並べ替え、行ごとの回答と既定値がある。旧CLIの受理仕様の別名や旧サーバーを判定する分岐は、今回のRustの起動に必要ない。
- 現行Rustの crates/protocol/src/pane_question.rs の Form、Open、Outcome は、厳密JSONの中で定義と回答を制限する。JSONの同じキーの繰り返しは入力の段階で拒否する。現在の質問は12問、20選択肢、フォーム16KiB、回答8KiBで保持される。
- crates/sodactl/src/pane_question.rs はフォームを構文検査してから現行pane.sockへ送り、回答を保持された同じ定義で確認してから標準出力に書く。追加型も同じ入口から処理できる。
- crates/server/src/runtime/ws/questions.rs と crates/server/src/runtime/questions.rs は、通常の現行WebSocketを登録し、runとフォームが同じ場合だけ回答を確定する。現行WebSocketの受信フレームとJSONの共通上限は16KiB。端末入力と他操作には個別のメソッドごとのサイズ判定がある。サーバーから送るフレームには1MiBの上限を使う。
- web/src/pane-questions.ts で定義と回答を境界検査し、components/PaneQuestions.vue でテキストと入力を表示する。question-screen.ts と既存のネイティブダイアログが表示切替、送信所有、フォーカス、IMEを扱う。

## 設計に反映する事項

- 有効な最大10,000文字の日本語と補助平面の文面を、同じ定義と回答で扱えるようにする。JSONのバイト長とコードポイント数を別々に検査する。定義と回答の48KiBの総量は、フォーム、CLI、質問を受け付ける通常WebSocketでそろえる。既存型の個別入力の制限と端末を含む他メソッドの制限は維持する。
- 変更された文面IDはサーバーが受理文面と定義から算出し、CLIで相関を確認する。リストと表の回答は、配列の集合・順序と、行・列の厳密な語彙を使い、回答者の申告に依存しない。
- TypeScriptの行と質問のIDには、既存の関連フィールドと同じ文字制限を使う。マップのキーに一般オブジェクトの継承プロパティが混ざらない状態で描画と送信を扱う。
- 入力型はコードやURLを実行しない。既存のkeyboard/IME境界を使う。順位は専用の移動ボタンと並べ替えのドロップを同じ移動操作に結び付ける。行の選択は同じキーボードで操作できる入力部品を使う。

## 残す検証

上限の境界は、ASCII入力のみの単体検証と区別して扱う。長い混在フォームを実CLIから表示し、Chromeの入力および実WebSocketで最大域を回答する。無効なrankとtableで質問が閉じないこと、IMEと端末フォーカス、cancelを既存経路と一緒に確認する。
