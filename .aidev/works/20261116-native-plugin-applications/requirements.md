# 要件: native plugin app / instance / semantic operation

## 背景 / 課題
上位native移行T7は実Node/Rust拡張の起動/承認/登録/配布と基本displayを受入済みだが、宣言済みmain view/追加viewを利用者がアプリとして開く紐付けと、拡張が公開する意味付き操作の呼出は未提供である。表示面があることだけをアプリの所有権とみなすと別pane/別実行へ誤配送する。新規利用者が現在のRust版だけで拡張アプリを使える状態へ進める。

## 目的 / ゴール
承認済みで実行中の拡張から現在利用可能なアプリ/追加viewを選んで開閉し、対象のworkspace/tab/pane・拡張・実行を取り違えず表示と公開操作を使える。通常保存/再起動後も同じUUIDの紐付けへ収束し、アプリだけのpaneのために不要なシェルを起動しない。
PJ charterは存在せず、出自は利用者の全機能native移行・aidev autonomous継続指示と上位20261115-native-sodashitsu T7。初回引継ぎや旧互換の要求は無い。

## ユーザーストーリー
- US1: 新規利用者として、導入・承認した拡張のアプリ/追加viewを現在の作業場所に開きたい。なぜなら端末コマンドや手製表示IDを調べずに使えるから。（受入: AC1, AC2, AC3, AC-I1〜AC-I5）
- US2: エージェント/CLI利用者として、対象アプリの公開操作を調べて一度呼び、結果を確認したい。なぜならGUIと同じ拡張処理を安全に自動化し、不明な処理を重複実行したくないから。（受入: AC4, AC5, AC6）
- US3: Rust/JavaScript拡張作者として、同じ現在の拡張契約で対象と操作を扱いたい。なぜならNode実行かRust実行かでアプリの寿命・権限を変えたくないから。（受入: AC2, AC4, AC7）

## スコープ
### 対象
- 現在登録のmain view/追加viewと実行/承認状態から利用可能なアプリ/配置を知る入口、利用者による作成/追加/削除/閉鎖と現在対象への紐付け。
- 現在domainと通常保存/復元、実Hub/Authorityへの即時publication。main app表示と追加viewを既存display/端末へ接続し、アプリpaneのためだけのダミーPTYを作らない。
- 拡張の公開操作登録・対象を一意に特定した一覧/呼出・当該実行だけの返答。実Rust/Node SDK例、認証済みAPIとsodactlからの一覧/呼出、基本Vue操作導線。
- accepted操作の一度配送/既知IDの結果観測、取消・停止・切断・期限・対象変更時の実効果/不明/回収を区別する。
### 対象外
- artifact HTTP表示、task/desktop service routing、agent/Git/remote等の業務provider、完全CLI/TUI、desktop/native OS実機・正式性能。上位残taskとして保持する。
- 旧Node状態/設定/認証/IDのreader・初回移行・後方互換・旧JS quirk再現。別コンバーターも本workでは作らない。
- 作者の任意JSON Schemaの意味をサーバで実行/評価する機能、任意入力をshellへ渡す機能、OS sandboxや配布物署名。

## 機能要件
- 利用可能な宣言と対象・範囲・project条件を利用者に示す。クライアントの表示名やextension keyだけで許可を決めず、確定時の現在登録/実run/対象/権限を確認する。未承認/無効な拡張を呼出の副作用で起動しない。
- app/追加viewの紐付けは、作者が任意の面をsetした事実とは別に、利用者が確定した現在の対象に結び付く。別owner/root/古いrunや存在しない宣言は他の対象へ自動置換しない。
- main appは現在の宣言した表示を選び、準備中/未提供/停止/設定による禁止を理由付きで表示する。表示失敗をPTYや別アプリで隠さない。通常terminal paneとその入力/購読/resizeの所有を維持する。
- 公開名/説明/入力宣言と呼出/結果には有限の数・byte・depth・同時実行・期限を設ける。公開操作の名前と対象の現在紐付けを検査し、入力の意味の検証は作者が行う。公開一覧を任意コードとして評価しない。
- 既知IDは同じintentに固定し、切断/timeout/対象失効後の処理を未実行と決めつけず、mutationを自動再送しない。caller取消でaccepted配送/期限/cleanupの所有を失わない。
- pane/tab/workspaceのIDはUUID、CLIの短縮指定は既存の一意な4文字以上の規約へ従う。保存/復元で再採番しない。追加viewのインスタンスにも再利用しない識別子を持つ。

## 非機能要件 / 制約
full/autonomous aidev、root実装/一次照合、重要taskcheck/cross/fresh finalと修正再review、各task local commit、途中push無し。数十file見込みならtasksで高結合境界へ単層分割し親が全結合を受入。元repo/固定参照/稼働server・PTY/実state・資格情報は不変更、明示private fixture/state/HOME/portだけを使う。Nodeは通常JS拡張の実行に維持し、Rust SDKも実processで検証する。通常保存のmissing optional値と旧形式readerを混同しない。資源上限とOS heap/CPUを混同しない。既存displayの実connection grant/epoch/版/ACK/取消と入力の所有を保持する。

## 完了条件（受け入れ基準）
- [x] AC1: 現在登録/実run/対象を入力に、利用可能なmain/追加viewを一覧し、現在の宣言・project/target/配置条件に合うものだけを確定できる。変更/停止/未承認/別scopeは固定成功や別対象へ落とさず理由を返す。
- [x] AC2: 実create/add/remove/close・通常保存/再起動を入力に、app/viewのUUIDと現在紐付けが保たれ、不要なPTYが起動しない。Hub/current Authorityへ即反映し、旧run/別owner/root/失効・遅い処理から越権配送/復活が無い。
- [x] AC3: 実served Vueでmain appと追加viewの現在の表示/未提供・禁止・停止が区別でき、適切な作者/対象へ収束する。既存terminal/基本display/設定と通常操作を壊さない。
- [x] AC4: 実Rust/Node拡張が公開する操作の登録/置換/一覧/一度呼出/返答がcurrent APIと実CLIから使え、対象は一意に決まり当該runだけが返答できる。偽target/未公開名/旧runの結果は受理しない。
- [x] AC5: caller取消/切断/期限/停止/対象変更と遅い返答を入力に、accepted配送/結果/実effect・不明/cleanupとknown IDが追跡でき、mutationの自動再送が無い。
- [x] AC6: 選定した数/byte/depth/頻度/保留/結果保持上限と実slow peerを入力に、過負荷の非破壊拒否・有界回収を確認。診断へ作者本文/入力/結果/資格情報を漏らさない。
- [x] AC7: 子単独と親の実Rust/Node/現在権限/API/CLI/served Vue結合、重要負対照/exact復元、committed外部smoke、独立点検/最終reviewが通る。未検証OS/正式性能・残機能を手順と進捗へ引き継ぐ。

## 相互作用の受け入れ基準
- [x] AC-I1 開く/閉じる: 名前付き入口で利用可能なapp/viewと対象を開け、確定前の閉じる/取消では紐付けを変更しない。作成後の閉鎖は実結果で確認する。
- [x] AC-I2 確定/取り消し: 現在の宣言・対象・scope/project条件を確認して一度確定し、待機中に変われば再確認する。不明な作成/追加/閉鎖/操作を自動再送しない。
- [x] AC-I3 キーボード: Tab/Shift+Tab/Enter/Space/Escapeで入口→選択→確認→結果→戻るを通せ、利用不能の理由も読める。
- [x] AC-I4 フォーカス: dialog初期focus/生存openerへの復帰を定め、遅い作成/表示/結果で新しい選択を奪わず、停止・close後のcallbackを無効にする。
- [x] AC-I5 既存操作: app/view選択や内容内のkey/wheel/pasteをterminalへ漏らさず、端末の入力/IME/選択・同時pane/狭幅/zoom/resize/基本displayの所有を維持する。

## 未確定事項 / 調査で確定すること
現在domain/Hub/保存のapp種別とproject文脈、登録main/viewとDisplayPorts/現在SDKへの結線、公開操作の所有/有界結果観測、必要なCLI/Vue導線の割れ目をresearchで一次照合する。利用者判断を必要とする新たな製品方針変更は現時点で無い。
