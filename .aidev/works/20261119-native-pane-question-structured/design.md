# 設計 — 複合型のペイン内質問

## 依拠する既存の事実

- 現行の定義と回答の検査は crates/protocol/src/pane_question.rs の Form と Outcome、同じ定義によるCLI側の再検査は crates/sodactl/src/pane_question.rs の linux::run にある。
- crates/server/src/runtime/http.rs の websocket が受信枠を設定し、runtime/ws.rs の受信ループがメソッド別のサイズを検査する。runtime/ws/questions.rs がローカル登録を使い、runtime/questions.rs の Screen::respond が同じフォームとrunを再検査して確定する。
- web/src/pane-questions.ts が受信定義と送信値を検査し、web/src/components/PaneQuestions.vue がローカルの表示とフォーカスを持つ。接続と更新は web/src/question-screen.ts が所有する。

## 入口と定義

現行の Linux ペイン内の sodactl ask、pane.sock、通常WebSocketの登録と質問操作、Vueの質問ダイアログを使う。定義は現在と同じ title、intro、questions の形を持つ。各問は現在の id、label、required と任意の help を持ち、新しい type ごとに以下を指定できる。

| 型 | 追加する定義 | 応答 |
| --- | --- | --- |
| edit | text は初期文面で省略時は空。rows は1〜60の行数で既定6。mono は省略時true | 文面を文字列で返す。末尾のUnicode空白を除去した結果で比較する。requiredの場合、空の結果を拒否する |
| rank | options は1〜20の選択肢。default があれば全選択肢の置換で、無ければ定義順 | すべての選択肢IDを一度ずつ並べた配列 |
| table | options は1〜20の選択肢。rows は1〜20の行。行は value、label、任意の default を持つ。任意の default、row_label、pick_label を定義できる | 行IDすべてをキーとしてそれぞれの選択肢IDを値とするJSONオブジェクト |

表の初期値の優先順は行のdefault、問のdefault、最初の選択肢。選択肢にない既定値、rankの不正なdefault、行の重複を定義エラーとする。各追加型には回答が必要で、editではrequiredがfalseの場合に空の文字列を使う。rankとtableの表に入力した値は必ず全項目を含む。既存3種類は現在のrequiredと未入力の挙動を維持する。

## 契約と上限

- ID・ラベル、選択肢の既存形式、12問の上限、既存テキストの2KiBを維持する。editの文面は10,000 Unicodeコードポイントまで。複数の文面を同じ質問で使う場合、UTF-8 JSON全体のフォーム48KiB・回答48KiBにも収める。
- 通常LinuxのWebSocketだけが質問の操作用に48KiBに包絡分を足したフレームを受信できる。既存のメソッドごとの検査を全操作に適用する。マシン橋渡しやLinux以外は今の共通上限を使う。現在のサーバーからの1MiBの枠以下でフォームを返す。
- 現在の二重キー検査を定義、WebSocketの回答、CLIの結果まで通す。回答は定義の種類と一致し、rankはID集合と長さ、tableは行集合と値、editは文字数・制御文字・空値を照合する。
- 現行の Screen::respond がフォームから回答を確定する。editの回答は末尾の空白を除去し、同じ整形をした初期文面と比較する。変更された定義上のIDを質問順の edited に入れ、0件なら欄を省く。CLIは保持した同じ定義で結果の値、ID集合と順序を検査する。既存型だけの回答JSONは従来と同じ形にする。
- 許可されない回答、受け付ける前の期限、run・画面の失効に対し、既存の所有境界を使う。回答を検査できなければそれを確定せず、同じ質問に回答し直せる。

## Vue

既存のVue質問ダイアログにtextarea、順位のリスト、行ごとの選択テーブルを足す。編集の文面と順番、行の回答の下書きは表示中の同一フォームだけに持つ。テキストはHTMLとして解釈しない。編集は行数・等幅設定を反映し、IME中は回答を送らない。順位にドラッグ移動とラベル付きの上下ボタンを備え、境界を越えず、操作後のフォーカスを保つ。表は5選択肢以下を行の選択ボタン、6以上を行の選択欄にし、各行と選択にアクセスできる名前を付ける。既存の閉じる、取り消し、端末へフォーカスを戻す動きは共通部を使う。

## 受け入れ対応

- AC1 editの初期値・表示、必須、変更算出とIME。
- AC2 rankの有効な初期値、順序、ポインタとキーボード、無効な回答。
- AC3 tableの既定値の順、入力と行対応、無効な対応。
- AC4 現行資格、サーバーと同じフォームの境界、旧3型との混在、字数とUTF-8サイズ。
- AC5 実CLIとWebSocket・ブラウザー、既存回帰、負対照、利用手順と独立レビュー。
