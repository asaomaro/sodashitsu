# 判断記録

## D1 選択したSSH先のGit閲覧から端末復帰までを一つの作業にする

親計画T9.04で、Linux通常TUIの遠隔補助操作が残っている。先行作業で登録済みSSH先の端末操作とローカルTUIのGit閲覧を受け入れた。遠隔WebでのGit閲覧も受入済みで、通常TUIのSSH先Git閲覧はその対象外だった。今回の受入は、選択済みSSH先で既存の `Ctrl+B G` から四つのGit読取りを使い、閉じて同じ現在runへの入力を続けるところまでとする。親台帳ではT9.04の範囲を扱う。 [親計画](../20261115-native-sodashitsu/tasks.md#t9) [遠隔Web Gitの要件](../20261128-native-web-remote-git-review/requirements.md#対象外) [今回の要件](requirements.md)

## D2 designの前にresearchを挟む

通常TUIの遠隔Git拒否と現行の四つの読取り先は主担当が製品ソースで確認した。要件は利用者に見える操作と対象の境界までを定めた。既存のTUI画面、遠隔Webで受け入れた認可・読取り、および通常TUIの遠隔実行確認をどこまで使えるかはresearchで確かめる。調査対象は読取りと取消の所有、接続/PJ/runの更新を画面が観測できる範囲、固定TypeScriptとの対応、実観測の条件。一次資料の照合と工程の判定は主担当が行う。 [拒否の入口](../../../crates/tui/src/view/tab.rs#L326) [Git読取りの入口](../../../crates/tui/src/connection/git.rs#L170) [今回の調査項目](requirements.md#researchで確かめること)

## D3 要件の独立点検

別のSol mediumコンテキストのR1で、観測した対象交代後の表示済み旧結果の扱いと、取得中表示の検証条件が不足すると指摘された。既存AC3/AC4に最小追加し、ACは10件のままとした。R2は指摘0。観測していないPJ往復や同パス実体の連続性を保証する要件へ拡張していない。 [R1](evidence/doccheck-requirements-r1.md) [R2](evidence/doccheck-requirements-r2.md)

## D4 既存の遠隔読取りとTUI操作を設計の起点にする

選択済みEndpointが遠隔の場合、既存の生パスHTTPは要求を拒否する。A/Bの四POST、機器scope、PJの管理WS、Gitの読取り実行は先行経路がある。Gitの404と非稼働の違い、機器エラーとBのGitエラー、閲覧中のrun観測は既存の読み替えだけで解消できないためdesignで扱う。固定TSで主担当が確認した選択接続と操作の意味を参照し、画面の操作は現行TUIを起点とする。 [調査](research.md)

## D5 実TTYと実PTYの観測を検証の起点にする

現行ローカルGit用の実TTY試験とA/Bの実SSH・Git fixtureを利用候補とする。既存試験が直接観測していない同一絶対パスの別実体、Gitオブジェクトの前後比較、失効後の現在フレーム、取消と実回収は設計時に証拠を定める。この調査段階での製品実行は行っていない。 [試験fixture](research.md#f7-試験fixtureの再利用範囲q4)

## D6 GitのHTTPと閲覧の失効を既存の所有範囲に置く

Git専用HTTP処理でlocal/remoteの四POSTとGit statusを扱い、既存の一般HTTPの許可範囲を保つ。選択済みbindingの状態、Aの機器エラー、BのGitエラーと、Git statusの404・非稼働の区別を維持する。遠隔画面はPJ・接続・runの観測点で旧結果を無効にする。常時ポーリングや新規server通知を増やす案は、今回の観測境界と既存予算に対して不要と判断した。既存の責務・依存とwire型を維持し、通信、閲覧と復帰、実証の三タスクへ分けられるためarchitecture工程は挟まない。 [仕様](design.md)

## D7 設計の独立点検R1を反映する

閲覧中のスクロールと、閉鎖後の復帰前に入れた入力を実PTYで照合する。復帰前の境界は私設SSH側で新しい復帰WS応答を保持して確かめ、画面は既存のVT観測スクリプトで復元する。成功POSTの後だけPJ・runを追加照合し、通常の取得失敗と観測した対象失効を区別する。 [検証とエラー処理](design.md)

## D8 既存のVT観測器と設計の独立点検

主担当が `smoke_terminal_viewer.py::screen` と `web/scripts/observe-tui.mjs` を直接読み、キャッシュ済みの既存dev依存 `@xterm/headless` 6.0.0を確認した。Gitの完了した出力フレームをこの既存観測器へ渡し、独自のセル復元や新しい依存を増やさない。Nodeは試験専用。 [確認](evidence/existing-vt-observer.json)

別Sol mediumコンテキストの設計R1で、復帰前のキー/貼付け/スクロール注入の時点と、失敗したPOSTの後の対象確認が曖昧と指摘された。復帰WS welcomeの保持と実PTY0/1、成功POSTのみのPJ/run照合、通常失敗と確定した失効の分類を追記した。R2は指摘0。rootの実物照合では入力停止前のcap gateと、T1/T2共有の能力照会・失効分類も明確化した。 [R1](evidence/doccheck-design-r1.md) [R2](evidence/doccheck-design-r2.md)

## D9 接続・閲覧・結合を三タスクで準備する

利用者がGitを開いて端末へ戻る一連の経路に対し、通信の型とViewerの入場・失効だけを先に文書で固定した。三タスクのソース準備は互いのビルドやコミットを前提にせず、共通の凍結候補で検証してから個別にローカルコミットする。T1/T2は接続と入力の所有を独立点検し、T3は実操作の証拠を含めてcrossと最終レビューで点検する。 [タスク](tasks.md)

## D10 タスク計画の独立点検を閉じる

別Sol mediumコンテキストのR1は、共有getterの実装対象と、Git画面の次のclearが自然に来ない場合の確定手順の2件。T1の対象にgetterを明記し、T3は身元を照合した私設TUIへのSIGWINCH一回と次clearでフレームを確定する。境界が得られなければfixture失敗とし、負対照成立とは数えない。R2は指摘0、被覆は10/10。3タスクの担当を固定し、全ソース準備後に主担当が実行前照合と共通検証を行う。 [R1](evidence/doccheck-tasks-r1.md) [R2](evidence/doccheck-tasks-r2.md)

## D11 ローカル操作を保ち、能力欠落と輸送遅延は私設SSH側で作る

実装前照合で、未対応Git起動はSignalsだけでなく同readのViewer境界でも拒否せず通常入力を保つ必要があると確認した。同じ担当ファイル内の境界処理を追加対象とし、アンカー外読解を1件記録する。実装後の主担当の静的照合では、ローカルのPJ失効の文言とEsc二段操作の変化を検出した。既存ローカルdriverを変えず、その操作を維持するよう調整した。この時点で製品実行や試験は行っていない。

能力欠落は、私設SSH中継でHelloのGit能力だけを除去し、実Aのscopeへ反映する方法を選ぶ。主担当が既存Helloの許可するsubsetとscopeの能力取得元を直接読み、Terraも内部整合を照合した。輸送遅延は対象channelだけを保留し、SDB1のstream全体連番は実送信順で私設中継が付け直す。製品の認証やAPIには観測用の変更を加えない。実TTYでの表示・入力継続と、単体の照会開始0件は証拠を区別する。全ソース凍結後の結合検証が完了するまでは未実証として扱う。

## D12 私設namespaceでシステムローダーの所有を再現する

最初の実SSH試験は、機器選択と端末表示の後、Gitが `git_unsupported` を表示して失敗した。主担当が記録したTTYを既存VT観測器で読み、serverのローダー選択の `st_uid == 0` 条件を直接確認した。私設namespaceの `--map-current-user` はホストrootを写さず、ローダーはUID65534になる。別のOS単独対照でもこの値とLandlock ABI3を確認した。

製品の条件は変えず、試験のuser namespaceを `--map-root-user` とし、ホストroot所有・非group/world writableなローダーとSHAが一致する私設コピーを、同じ私設mount namespace内の解決先にbindする。OS単独対照ではコピーが内部UID0になり、ローダーによるGitの依存列挙が成功し、ホストの元ファイルはmetadata/hashとも不変だった。A/Bごとに別コピーを作り、上書きで実行中のローダーを変えない。実製品との結合、資格のUID対応は再確認が必要。OS対照を製品受入へ数えない。 [失敗と実行の記録](test-result.md)

## D13 既存ローカル回帰の起動同期を、現在の入力隔離に合わせる

旧normal driverは最初のGit起動で表示を得られず、今回候補だけでなく前の受入済みscrollback-v5配布物でも同じ失敗を再現した。旧driverは起動時のprobe offsetからresize後のheaderを探すため、resize前のheaderでも先へ進める。現在の入力隔離は投影paint/ACK前の入力を破棄する。これらは起動同期不足と整合するが、記録したTTYだけで破棄の時点を特定したとは扱わない。初回runnerの終了143の送信元も未特定として残す。

ローカルの機能期待を弱めず、既存の私設Unix LocalTapを再利用する準備helperと、5つの既存Git driverの初回同期をT3の対象へ加える。選択paneの投影ACKを観測し、実TTYから1回だけ送る無害な入力の実PTY受領・新promptを前提として、Gitの操作へ進む。raw producerのfenceは受領ログに残し、それをbaselineとしてGit中の追加0と復帰後の識別キーを照合する。固定待機・キーの再送・ログの消去で成功を作らない。ソース準備後に主担当が照合し、同じ配布物を使う。機能の追加やタスク再分割は行わない。アンカー追加の読解を1件として記録する。

## D14: 利用者の最新指示によるGitHub作成・全履歴push

- 背景: 利用者が途中pushを許可し、TypeScript版をsodashitsu-ts、Rust版をsodashitsuと指定した。従前の全移行完了までpushしない指示を今回の公開について上書きする。
- 決定: asaomaro/sodashitsuをsodashitsu-tsに改名し、同じPUBLICのRust repo asaomaro/sodashitsuを作成。全7ローカルbranchを履歴変更なしでpush、既定mainも70cf3790へfast-forwardした。元TSのコード/未コミット差分は変更せずorigin URLだけ更新。PRは作らない。
- 影響: 本workの実装61a42bfb・954377f4・70cf3790は既定mainへ既着地。deliverは事後記録としてfiles_changed/insertions/deletionsを0にし、工程記録だけ追加コミットする。最終独立R1指摘0と外部smoke0は本workのreview.md/test-result.mdを参照。
