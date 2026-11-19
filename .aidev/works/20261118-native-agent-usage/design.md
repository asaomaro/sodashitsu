# 設計 — 現在のClaude Code・Codexペインの利用状況

## 入口と表示値

- `POST /api/v1/agents/usage` は通常ログインのCookieと、既存の完全な `workspace_id`、`pane_id`、`run_id` だけを受け付ける。本文は1KiB、余分・重複欄を拒否する。通常ログインの現行runと会話をHubのスコープで取得し、その発行元がこのサーバーのContextと同じことを受付で検査する。返答前にも資格・runと同じ会話の世代を検査する。匿名、ブリッジ、期限と古い対象は既存の定形失敗とする。（AC3、AC4）
- 応答はversion 1、指定した3つのID、status、usageで、8KiBまで。statusは `recorded`、`unreported`、`unavailable`、`not_recorded`。後ろ3つはusageがnull。親が報告されていない場合はunreported、記録が安全に開けないか見つからない場合はunavailable、安全な記録の範囲を読んでも数値が無い場合はnot_recorded。探索や記録の範囲に達したときは `partial` を応答に明示する。失敗と成功ともにno-store。ログの場所、実会話ID、応答ID、プロンプト、例外の本文を返さない。（AC1、AC2、AC3、AC4）
- usageは `engine`、 `basis`、 `model`、 `tokens`、 `breakdown`、 `context`。値の無いmodel・内訳・コンテキストはnull。tokensは安全にJSONで表現できる非負整数のinput/output/cache_read/cache_write/totalを保持し、推論があるときはreasoningを返す。Claudeのbasisはtranscript、Codexはcumulative。Claudeはmainとsubagentsの内訳を保持する。Codexは利用可能な直近の総数と窓の上限をcontextに保持する。（AC1、AC2）

## 記録の特定と読み取り

- サーバー起動時の絶対HOME、CLAUDE_CONFIG_DIR、CODEX_HOMEを候補に使う。記録の根はClaudeのprojectsまたはCodexのsessionsだけ。保存先は現行報告の妥当な名前から組み立てる。Claudeはprojects直下のフォルダの中にある名前が完全一致する親ファイルを使い、同じIDが複数あれば観測した更新時刻が新しい候補を選ぶ。子は同じ親の隣の同IDフォルダ／subagentsにある `agent-*.jsonl` のみ。CodexはUUIDをファイル名末尾に持つ日付別rolloutを新しい日付から探索し、同じFDから先頭の `session_meta.payload.id` を照合する。（AC1、AC2、AC3）
- 起動時の設定で指定した根を検証し、その下の全階層を親FDから1段ずつ開く。現在UID所有で他ユーザーが書き込めない物理ディレクトリと通常ファイルだけを利用する。ファイルは単一リンクとし、開いたFDの読取り前後のメタデータと名前を検証する。検索は要求全体でディレクトリ512個と名前5000件、関連する子ファイルは最大16件。超過時は部分を示し、まだ候補を見つけていなければunavailable。パスの照合にフック由来のファイル名、ユーザーのRPC引数、親の環境以外の標準入出力を使わない。（AC3、AC4）
- 1要求の実読取りは4MiBまで。Claudeは親記録の先頭2MiBまで、子は1個512KiBまでを同一総枠内で読む。Codexは先頭64KiB以内のID照合と、単独の同じFDから末尾2MiBまでを読む。途中で切った行と改行で確定していない最終行は採用せず、1MiBを超える行、JSON深さと値・応答ID数の超過は部分扱い。ファイル全体の最大は2GiB。走査のために記録を書き換えない。（AC1、AC2、AC4）

## 集計と所有

- Claude Codeはassistantの `message.usage` を同一応答IDにつき一度集計する。message.idか外側のuuidが安全な長さと形の場合だけ採用する。主と子の共通の有限ID集合を使い、8192個で新規集計を打ち切る。合成モデルや明示的に別親と確認できた主記録の行を数えない。子は現在の親会話に属するファイルから得る。合計を表現できないときは対象行を除き部分とする。主会話の最新の有効なモデルだけを返し、モデル名は英数字で始まる短い英数字、点、下線、ハイフンに限定する。（AC1、AC3、AC4）
- Codexは `event_msg.payload.type=token_count` で、有効な累計がある最新の行を採用する。inputから記録にあるキャッシュ値を控除し、reasoningをoutputに加え直さない。総数は記録にある必須の非負整数を使う。累計オブジェクトに総数が欠ける行は採用せずpartialを真にし、それ以前か以後に有効行があればその最新値を返す。有効な行が一つも無ければnot_recordedとする。usageオブジェクト自体が無い通知は値を変えない。モデルは `turn_context` の安全な名前を使う。情報のない新しいイベントで有効な数値を消さない。直近/窓は有効な場合だけ取得する。末尾範囲しか読まなかった場合でも最新の有効な行が取れれば累計は記録どおりで、モデル等が欠ける場合は部分とする。（AC2、AC4）
- 同時2枠の独立したI/O所有者を作り、一要求4秒の絶対期限を使う。クライアントの切断、セッション失効、サーバー停止、タイムアウトで所有する処理を取り消し、実作業を回収してから枠を返す。他ペインや端末を止めない。SourceとHubのロックは小さい妥当性の検査だけで保持し、ファイルI/OやJSON行解析はIO側で行う。現在性が変わった結果を破棄する。待機中の起動や定期走査は行わない。（AC3、AC4）

## 依拠する既存の事実

記録の形、現在性の検査、ソースは [調査](research.md) に記録した。実行基盤は既存の `sodashitsu-persist::operation::OperationPool` と `runtime/panes/work_binding.rs` のBindingScopeを使用する。

## 検証

- AC1: 実形状のClaude記録、重複、親と子、部分取得、欠損値を検証する。
- AC2: 実形状のCodex先頭と末尾、異なるID、最新の累計、無効イベント、キャッシュと文脈を検証する。
- AC3: 実ペインの現行資格、別ペインと会話、終了後の古い結果、匿名とブリッジを検証する。
- AC4: 物理リンク、探索と読取り上限、切断・期限と本当の回収、プロンプト等の非公開を検証する。
- AC5: 独立したHOMEと配布用実プロセス、負対照、独立レビューを記録する。
