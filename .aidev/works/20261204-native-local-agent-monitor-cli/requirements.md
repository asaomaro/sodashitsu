# 要件: 通常CLIで担当を見つけて確認・待機する

## 背景 / 課題
Rust移行の親work T9.04.agent-schedule-extensionsで、通常CLIのエージェント管理入口が残る。TypeScript版の一覧・現在画面確認・状態待機に相当する利用操作をまとめて扱う。利用者の継続指示を起点とするfull/autonomous。charterなし。

## 目的 / ゴール
外部プログラムと利用者が、対象エージェントの現在の実行を見つけ、画面と状態を確認し、同じ担当の状態変化を有限時間待てる状態。

## ユーザーストーリー
- US1: 担当を監督する利用者・プログラムとして、一覧から現在の担当を選び、出力を調べてidle（入力待ち）またはblocked（承認・質問などで停止）の観測を待ちたい。各read/wait開始時に解決した実行・担当を途中で取り替えて誤認しないため。（受け入れ: AC1, AC2, AC3, AC4, AC5）

## スコープ
対象は通常認証のローカル接続でagent list/read/wait。現在のUUIDまたは一意な4文字以上のpane接頭辞で選ぶ。既存get/usage/subagents、graph、pane操作は保持する。
対象外はprompt/start/rename、remote machine、TSの旧出力・status・ANSI quirks互換、保存形式移行、新規TUI/Vue画面。既存Vue/APIの状態観測を再利用する。

## 機能要件
一覧から対象のworkspace/tab/pane/runと観測できたagentを区別する。画面確認は現在の可視文字画面と指定した末尾行数を返す。待機はidle/working/blockedを明示して指定し、unknownを成功としない。対象の実行またはagent instanceが変われば停止する。全操作は有限deadline、出力と入力は有界、読み取りのみ。同一性の保証起点は各read/waitの開始時に対象のrunと最初のagent instanceを取得した時点であり、別コマンド間の固定は行わない。idleは現在の入力待ちの観測であり、過去に送った特定ジョブの完了保証ではない。認証失敗・対象不在・曖昧・未検出・変更・待機期限・観測不能を成功と区別する。

## 非機能要件 / 制約
AGENTS.mdの新規利用方針、既存release target、root一次照合/実行/GitとSol/Terra分担に従う。実サービス・実state・資格情報は触らない。リストの一時的な観測失敗を空の成功一覧として隠さない。端末由来の制御文字をstdoutへ無防備に流さない。画面を読む前後に同一担当を確認し、同一paneの再起動・agent差替えを成功扱いしない。

## 完了条件 (受け入れ基準)
- [ ] AC1: agent listで現在の担当とworkspace/tab/pane/runの識別子が確認でき、通常shellや停止paneをagentと誤表示しない。真の空一覧と観測不能を区別する。
- [ ] AC2: agent read PANEで選択した担当の現在の可視画面を取得でき、末尾行数を指定できる。画面取得中の実行・担当変更を拒否する。
- [ ] AC3: agent wait PANE --until idle|working|blockedで同じ担当を待ち、既に一致すれば成功、期限・消失・変更・unknownは適切に区別する。
- [ ] AC4: 通常session/URL/CA設定で認証し、有界入出力とdeadline、UUID接頭辞の一意性、安全な表示、失敗exitを検証し、既存CLIへの退行を起こさない。
- [ ] AC5: 隔離した実server/実PTY/実CLIで一覧→画面確認→待機が通り、対象変更を成功としない。利用手順・限界と検証証拠を残す。

## 未確定事項 / 確認したいこと
利用者判断を要する事案なし。具体的な列挙・同一性確認・入出力形式は既存APIを一次照合してdesignで確定する。
