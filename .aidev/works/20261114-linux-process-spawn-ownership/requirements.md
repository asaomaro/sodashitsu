# 要件: Linux拡張プロセスの起動失敗時の所有

## 背景 / 課題
利用者のRust移行全taskをaidev/autonomousで完了する指示を継続する。前work20261114-pty-linux-adoptionのD5/D7で、Tokio1.54.1はstd Child生成後のpidfd/pipe/signal登録でErrとなり得ることをrootが一次確認した。既存crates/extension-host/src/process/linux.rsはTokio spawn成功後にGroupGuardを作るため、その途中失敗窓の子を所有できない。親T4の未完了範囲として修正する。charterなし。

## 目的 / ゴール
拡張のプロセス起動やpipe登録が途中で失敗しても、今回作った子/groupとFDが取り残されず、通常のNode/native通信と停止がこれまでどおり使える状態。

## ユーザーストーリー
- US1: 利用者として、拡張の起動が失敗しても裏にプロセスやFDが残らないでほしい。軽量な常駐基盤と再起動の安定性を保ちたいから。（AC1, AC3）
- US2: 利用者として、安全性修正後も既存のNode/Rust拡張が同じ通信と流量制御で動いてほしい。既存拡張を変更せず使い続けたいから。（AC2, AC4）

## スコープ
### 対象
Linux process transportのstd child生成/所有/pipe登録/失敗cleanup/終了回収境界を修正する。実子による登録失敗の感度検査と回帰、FD/group/回収・期限の検証。
### 対象外
Node/Vue/Python製品の書換、NDJSON形式/public APIの変更、拡張承認/package/serverの新機能、他OS/PTYの新機能。親T4全体や移行完了を今回だけで宣言しない。

## 機能要件
- F1: 子を作った直後から停止可能な単一所有があり、以後のstdin/out/err登録のどの失敗経路でも、所有したgroupを停止しFDを解放、子を回収する。
- F2: WNOWAITによるleader未回収保持→最後のgroup停止→回収の順を保ち、所有失効したIDへ再wait/killしない。取消/Drop/起動途中の失敗も同じ所有条件を守る。
- F3: EOFだけで生きているleaderを終了扱いしない。回収/IOの期限超過や不完全を隠さず、所有失効の場合もIO期限を正しく報告する。runtimeの寿命前提と通常group/逃避子の境界を明示する。
- F4: Node/native/legacy起動、既存のenv/argv/cwd/NDJSON/制限/rate/log/取消/停止/既定unsupportedとpublic APIの意味を維持する。

## 非機能要件 / 制約
既存の別プロセスNDJSON/Node据置/Rust拡張方針を維持。元repo/稼働server/実state/paneは不変更。実試験は明示的に作ったfixtureのPID/groupだけを操作する。依存ソース/原典の一次照合はroot限定。全体testを理由なく二重実行せず、task単位local commitと最後まで途中push無し。

## 完了条件 (受け入れ基準)
- [x] AC1: 子生成後のpipe登録段階の失敗を実子で注入し、停止/回収/FD解放を確認する。修正だけを外す負対照で狙ったruntime失敗を観測し、残したfixtureを安全に片付けてsource exact復旧/positiveを確認する。
- [x] AC2: 既存Node/nativeのprocess/launch/flow/input/request/controller回帰とrelease往復、env/argv/cwd/EOF/rate/log/public APIを維持する。default build/非対応条件も維持する。
- [x] AC3: 最終signalより前のreap禁止、所有失効/Drop/取消/normal exit/TERM無視の通常group、IO/回収期限の報告とFDを検証し、runtime終了前に待つ前提と残る制約を記録する。
- [x] AC4: root一次照合/重要taskcheck/cross/適切なworkspace checks/外部committed14smoke/独立最終reviewと修正再reviewを通し、local着地後も親T4未完了のまま次移行taskへ継続する。

## 未確定事項 / 調査
現在のTokio Childとpipe/task/cleanupの全経路、private std Childと事前SIGCHLDへ置き換える範囲、登録失敗を安全に再現/cleanupする検査点、IO期限とownershipの既存結合をresearchで確定する。
