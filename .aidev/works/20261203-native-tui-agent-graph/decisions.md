# 決定記録

## D1: 通常TUIのローカルグラフを一連の利用単位として移行する

- 背景: native移行のT8.18.graph-tuiが残り、通常TUIには入口・画面が無い。TS固定HEADの実物にはgraph表示・ライブ窓・線フォーム・pane追加がある。
- 決定: full/autonomousの一つのworkで、利用者がグラフから設定と同run操作まで行える経路を扱う。上流はSol medium、実装/試験/独立点検はTerra medium、rootが一次照合・実行・CLI/state/commitを所有する。既存のユーザー包括許可を継続し、追加の方針判断が必要にならない限り止めない。
- 理由: 単なる公開型/キー/描画の微小workに分けず、同じ機能の層をtaskにまとめる。現行API・VTの部品を再利用する。
- 影響: researchで実行回数の正本と公開境界、線設定とpane追加の部分成功、ライブ窓の入力/解除所有を調べてからdesignへ進む。旧Node互換・新engine・他OS/新規遠隔graphは加算しない。

## D2: グラフ画面の有界な現在観測を追加する

設定revisionを変えない予約・払戻しがあり、履歴件数でも枠を求められない。通常画面が開いている間だけ現行の構成・設定watchとコンパクトな観測を使い、保存済みの使用数を読む。線の全文を反復転送せず、既存CLI・Vueの厳格な通信形式を保つ。 [調査 F6・F7](research.md#実行回数の正本q2)

## D3: 窓をクライアント内で所有し、実PTYの大きさを維持する

ライブ窓が既存の実PTYサイズを変えると、同じrunを利用する別クライアントにも影響する。窓は既存投影の可視領域を変え、確認済みの同じrunと描画世代で入力を扱う。識別できない修飾キーのために通常CRやEscを取り上げず、窓内に代替のprefix操作を置く。 [調査 F8〜F11](research.md#ライブ端末と入力境界q3)

## D4: ペインの作成・起動と監督線の結果を区別する

既存タブに作るペインのIDを保持し、受付したサーバージョブが作成・起動・選択された監督線の設定を順に所有する。監督線だけが未設定なら同じペインのその段階に限って明示的に続ける。WSやフォームの閉鎖で、受理された監督線がクライアントの未送信のまま残ることを防ぐ。現在の通常セッションと対象を各段階で確認し、既存の保存・起動・設定を使う。 [調査 F12〜F14](research.md#ペイン追加と途中結果q4)

## D5: 同時実行と操作IDを既存の起動所有に合わせる

進行中の追加は全体2件・同じ通常セッションに一つとする。既存の起動枠を共有し、後始末中も枠を返さない。候補取得で出した有期限のIDだけを作成に使い、同じ受付内容は既存記録を読む。継続は試行番号を比較し、記録欠落や保存結果不明から新規作成を推測しない。 [受付と試行の契約](design.md#共有設定と既存タブへのペイン追加)

## D6: 期限・資格失効後は、確定した効果に応じて継続を判断する

ペイン作成・起動・監督線の保存の各境界で、確実な未適用と受理済みの結果待ちを区別し、最後に確認した位置と実行を記録する。独立設計点検R2の指摘を受けて状態表を追加した。規定の2ラウンド後の修正は主担当が確認し、受理済み効果の精算・枠解放・失効資格の拒否をarchitectureと独立最終レビューの点検へ引き継ぐ。 [期限と失効時の状態表](design.md#共有設定と既存タブへのペイン追加)

## D7: T3は一つの利用タスクのまま、重ならない編集先だけを並行委譲する

- 背景: T3は受付済み起動の所有とフォームをまたぐ。共有要求型だけで未完了停止した候補を主担当が継続させ、承認済みの要求・結果の形と公開pathが揃ったため、待ち時間を減らせる境界ができた。
- 決定: server担当Terra mediumはprotocol/domain/server、フォーム担当Terra mediumはcrates/tuiだけを編集する。両者が境界を確認し、共有型はprotocolの `graph_pane`（`graph.rs`と隣接する機能専用モジュール）へ置く。型変更はrootを介して伝える。上流の接続ガイドはSol medium、一次照合と全実行・状態・Gitはrootが担当する。
- 理由 / 代替案: 全体を一作者が直列で書くより、編集ファイルが重ならず承認APIで接続できる部分を同時に進める。T3を細かいwork/taskに増やさず、別のbrokerや互換型を作らない。
- 影響: T3は依存T2完了後の同じwaveで進める一タスク、同じcheckmark・独立taskcheck・コミット単位を維持する。rootのfreeze/format/build/test前には両作者を停止させる。公開仕様・状態表・ACの変更はない。

## D8: グラフ保存は資格と期限を実際の受付点で照合する

- 背景: T3作者が、事前のGraphJob.checkとasync保存futureの実受付の間に資格失効競合が残ることを指摘。rootもstorage.rsのwriter待ち後にsave_graph_linksがasync start_waitingを行う現行経路を直読した。
- 決定: graphのCallerGrantと試行期限を、writer待ち後の同期pool.startによる実受付へ結び付ける局所拡張をstorage.rsへ加える。ロックをawait跨ぎに保持せず、まだ自分の保存を受け付けていないwriter待ちは期限で終了できるようにし、受付済み操作は既存monitor/settledで結果まで所有する。
- 理由 / 代替案: 保存futureの生成だけをheld-loginで囲む方法や、受付前に一度だけ資格をcheckする方法では、実受付時の失効を拒めない。既存の通常callerなし・物理grant経路は弱めず維持する。
- 影響: D6の状態表を実受付で満たすための実装アンカー追加。storage.rsをアンカー外探索1件として記録し、受付前失効/期限・受付後の効果判定と精算を関連試験と独立点検へ含める。公開仕様やtask数は変更しない。

## D9: 範囲拡張で見つけた既存preview試験の失敗をgraphの退行と分ける

- 背景: T3のcallerフィルターでpreview closeと呼出元終了の1件がfixtureの3秒待機に失敗。同じcandidateの単独実行でも、今回以前の保存済みserver試験binでも同じ失敗が再現した。rootは保存bin SHA/modeと該当実装・試験のsource不変を確認した。
- 決定: 生出力・出所・比較条件をtest-resultに残し、今回のgraph受入を検証した件数に混ぜない。現在mainを再ビルドして確認したという説明や、全サーバー試験通過という扱いにはしない。
- 理由 / 代替案: 変更していないpreview経路をこのグラフtaskへ混ぜて掘り続けず、PJの既存失敗切分け方針に従う。保存binの失敗はT3以前の存在を示す比較であり、製品かfixtureかの原因確定ではない。
- 影響: broader server診断は319 unique通過/1既知失敗/8ignoredと明記。graphの全AC・実TTY・通常binary・cross・最終独立reviewは引き続き必須。preview競合の原因調査は移行全体の後続候補として引き継ぐ。

## D10: 追加で見つけたUI境界は小さく修正し、全体点検へ明示して引き継ぐ

- 背景: T3の規定2回の独立点検後、root一次照合でpending Add中のEscがform内operationを消し、後着の有効receiptを不明と扱うことと、利用者へRust Debug表現を出す表示を確認した。またT1の同列ノード配置では左右portだけで線が内部を通る追加ケースを確認した。
- 決定: T3完了前に送信待ちmutationのEscは画面閉鎖だけとし、不変操作と結果の追跡を維持する。状態/理由を利用者向け文言へする。T1の縦portはT3確定後、同work内の局所追補として通常pairビルド前に確認・修正する。
- 理由 / 代替案: pending操作を未受付と推測して取消・再適用しない。work/taskを増やして点検上限を回避したり、タスク点検R3を作ったりしない。関連する実コードを通る試験と保存済み修正binの再通過で確かめる。
- 影響: T3の追加修正はforms.rsだけで、server検証候補から他sourceが不変なことをmanifestで確認し既存結果を再利用する。T1/T3の追加差分はcrossと独立最終reviewへ明示し、そこでの修正にも再reviewを掛ける。T4の実TTY・通常binary受入は省かない。

## デバッグ D1: test_defect / retry（coding round 1・2026-12-03T21:50:59Z）
- 根本原因: フォームの設定readback完了だけで再開Enterを送ったが、graph screenの鮮度と同revisionが未同期で、実TTYにstale拒否が出ていた。独立WSの10ms pollingは管理20件毎秒上限も超え得る。
- 修正方針: 新しい実装contextで、TUI自身の最新graph完成frameまたは同UI物理WSの改訂同期を待って次の確定へ進む。独立WS照会を上限内へ抑え、control frameを区別して記録する。固定sleepや独立WS状態だけで入力準備を推測しない。
- 確認方法: 同じ保存済み通常pairで実TTY pause/resumeとEsc、線CRUD・shell追加・窓入力を実行し、生TTYと実保存結果を照合する。
- 確度: high
- 次の行動: retry

## D11: T4の残る実操作は二つの独立したfixtureへまとめ、既存の状態検証を重複させない

- 背景: 通常2入口の一連の基本経路、Vue/CLI、旧通常の実ID負対照と同一保存pair再通過を確認した。12ACの残りについてSol mediumが既存のT3結果と照合し、実TTYで追加観測が必要な経路を整理した。
- 決定: 同じT4の中で、local state/form/engineの追加経路と、transport/entry/clipboard/imageの境界経路を別の試験ファイルでTerra mediumに準備させる。前者は新state scriptとsmoke入口、後者は新transport/entry scriptのみを担当し、編集先は重ねない。rootが一次source照合、全作者STOP後の固定・実行・工程記録・Gitを所有する。T4完了も受入率もまだ増やさない。
- 理由 / 代替案: 新workや細かいtaskへ増殖させず、既存serverのsocket-close所有・start/supervision retry・storage admission・nullable/bounds検証を再利用する。engine失敗はpreflightで拒否されるファイル削除を使わず、実行可能fixtureのprivate shebang interpreterだけを未作成にして、作成後の確実なexec失敗と同じpaneの明示Continueを観測する。rootが実装sourceの前後のpreflightとexec点を確認した。
- 影響: product Rustの変更は許可しない。必要なら不具合を該当T1〜T3へ戻して記録し、D10のcross/独立最終reviewへ引き継ぐ。全ての追加fixtureは同じ通常pairを使い、runtime source入力が変わるだけで再buildしない。

## D12: 使用回数fixtureはサンプリング待ち中も外側PTYの単一readerを維持する

- 背景: 正式external worktree smokeで待機中のouter write失敗を実rawで確認。source/runtime/binary/configは不変・復元済みだった。fixtureが3.2秒/1.2秒のsleepと配送predicate待ちの間に外側TTYを読まず、再描画bufferを詰まらせた。
- 決定: 定めたサンプリングの滞留時間と8秒の配送待ち上限を維持し、既存pumpおよびselectで同じreaderを回す。sourceとproductのtimeoutを変更しない。関連usage-onlyを同じ保存配布pairで再検証し、成功後に新しいコミットをexternal WTへ反映して正式smokeを再実行する。
- 影響: state fixtureだけの修正。crossの製品横断不変条件は変わらず、taskcheck/cross上限を迂回する追加roundを作らない。fresh final reviewへこの最終fixture差分を含める。T4の完了チェックは関連再通過後に復元し、全受入率の更新は全工程通過後に限る。

## デバッグ D2: logic / retry（coding round 2・2026-12-03T22:48:06Z）
- 根本原因: Form::replyが期限切れ旧idを無視してもshow_graphがfirst=trueにし、write_overlayがinputを再フェンスして有効なEscを破棄し得る。ログの個別競合時点は未計測だが機構はsourceで確認した。
- 修正方針: 現在のフォームに受理された返信と無視された旧返信を区別し、受理された変更だけがactivation fenceを要求する。接続層の遅延receipt追跡と実変更のfenceは維持。実caller/decoder経路の回帰と旧無条件fenceの負対照を用意。
- 確認方法: 関連release TUI試験と同じ保存修正test binary再通過、停止TTYと旧update応答解放下の実Esc/no resend、実変更fence維持、通常配布pairと正式external worktree smoke。
- 確度: high
- 次の行動: retry

## D13: 無視する旧フォーム返信は入力を再フェンスしない

- 背景: 正式v2の遅延update解放後Esc失敗について、rootとfresh debug D2が実sourceで機構を確認。Form.replyはpending idの違う旧返信を無視するが、その呼出元が無条件first=trueを設定し、write_overlayが現在の入力を隔離・破棄し得た。個別logのEsc受信時刻は未計測で、機構の確認と個別競合の断定を分ける。
- 決定: show_graphが実際に使うapply_graph_form_replyで現在pending idを照合し、受理される返信だけがfirst=trueを設定する。次のCommandがないSettings受理にも必要なfenceを残す。接続層での旧返信のdrainとaccepted Receipt追跡は変更しない。
- 検証: 実FormのUpdate期限→Settings→旧成功→Settings受理→旧成功→Escという回帰を追加。旧呼出元の無条件activation policyをfactored helperで一時復元して実assert失敗、source完全復元後に同じ保存fixed binaryで再通過した。新helper自体が旧版に存在したという説明はしない。実decoder/write_overlayの経路は新しい通常pairと実TTY faultで別に補完する。
- 影響: T3局所修正/新規1ケース。T3 taskcheckを規定2回からR3へ延長せず、残るcross R2とfresh全体reviewへ引き継ぐ。T4では実状態が変わるreadbackの完成を待ってから旧返信を解放し、その後のEscを実行する。遅延結果前に閉じる回避へは変えない。
