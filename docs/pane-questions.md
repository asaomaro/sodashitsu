# ペイン内のプログラムからの質問

LinuxのSodashitsuのペイン内で、`sodactl ask` が標準入力のフォームを読み、通常ログインで質問の表示を登録した画面に送ります。発信元のワークスペース、タブ、ペイン、runはSodashitsuが確認します。ペインのプログラムは現在の実行の資格で発信するため、通常ログインのトークンやCookieを渡す必要はありません。

```sh
sodactl ask --timeout 30000 <<'JSON'
{
  "title": "作業の方針を決める",
  "questions": [
    {
      "id": "method",
      "label": "どの方法で進めますか",
      "type": "single",
      "required": true,
      "options": [
        {"value": "short", "label": "簡易"},
        {"value": "full", "label": "詳細"}
      ]
    }
  ]
}
JSON
```

`title`、`questions`、質問の `id`、`label`、`type`、`required` は必須です。フォームの `intro` と各質問の `help` は省略できます。`single` と `multi` は選択肢を持ち、`text` は自由入力を受けます。質問のIDと選択肢の値はASCIIの英数字、ハイフン、アンダースコアで指定します。フォームには最大12問、各選択に最大20件の選択肢を入れられます。表示用テキストは文字として扱います。

`--timeout` は100〜600000ms。省略すると540000msです。フォームの入力は最大16KiB、回答JSONは最大8KiB。必須テキストは空白だけにできません。同時に受け付けるのはペインにつき1件、サーバー全体で8件です。

| 結果 | 内容 |
| --- | --- |
| `answered` | `answers` に質問IDごとの回答が入る |
| `cancelled` | `reason` に `screen_cancelled`、`pane_ended`、`server_stopping` のいずれかが入る |
| `timeout` | 設定した期限までに結果が決まらなかった |
| `unavailable` | 開始時に登録された画面が無く、`reason` は `no_screen` |

上の結果は標準出力にJSON一行、終了コード0です。資格、接続、枠のエラーは終了1、使い方と定義の誤りは終了2です。

## 画面が使うWebSocket

通常ログインで `/api/v1/ws` に接続した画面は、同じ接続で以下のメソッドを使います。 `question_subscribe` と `question_list` の応答は質問IDと発信元の一覧です。出入りは `questions_changed` で通知されます。通知を受けたら一覧を取得し、表示する質問だけ本文を取得できます。

| メソッド | パラメーターと効果 |
| --- | --- |
| `question_subscribe` | パラメーターを省略。画面を登録し一覧を返す |
| `question_list` | パラメーターを省略。有効な質問の一覧を取得する |
| `question_read` | `id`。発信元と一件のフォームを取得する |
| `question_respond` | `id`、発信元の `run_id`、`action`。 `answer` では `answers` を指定し、`cancel` では省略する |
| `question_unsubscribe` | パラメーターを省略。画面の登録を解除する |

登録した画面が同じサーバーの別のペインを見ていても答えられます。受付後に画面が切断した場合は、ペインが動いていて期限内なら再接続・再登録で表示できます。最初の有効な回答か取消だけが確定します。発信側のCLI接続が切れると質問を撤回します。

この段階はLinuxのCLI、サーバーと通常WebSocketの連携を提供します。Vueのフォーム、SSH先の画面、編集・並べ替え・表、画像・音・コード・成果物は後続の範囲です。
