# 要件: current PJのファイル一覧・検索・閲覧・編集

## 背景 / 課題
全機能Rust化の上位20261115-native-sodashitsu T8にはworkspace toolsとremote workが残る。受入済みT7 server taskの次に必要なoperator/desktop routingは、machine接続・固定PJの作業先サービスを必要とする。まず共通のローカルPJファイル機能を利用可能にし、後続remoteの作業先にも再利用できるようにする。charterは存在しない。元Node実装は機能調査材料だけで、旧wire/保存/quirk互換を条件にしない。

## 目的 / ゴール
利用者が接続先サーバの明示PJを対象にファイルを探して読み、他の作業者の変更を上書きせず編集できる状態。作業先やPJが変わった古い画面・遅い結果が別のファイルを更新せず、処理や保存結果が不明な場合に自動再送せず確認できる状態。

## ユーザーストーリー
- US1: 利用者として、PJのフォルダ一覧・ファイル名/内容の検索から必要なファイルを開きたい。なぜなら端末コマンドや別のプラグインを使わず作業対象を確認できるから。（AC1, AC2, AC3, AC6, AC-I1〜AC-I5）
- US2: 利用者として、内容を編集し、競合やPJ変更を確認してから保存したい。なぜなら他のエージェントや自分の別画面の作業を失わずに済むから。（AC1, AC2, AC4, AC5, AC6, AC-I1〜AC-I5）
- US3: 管理者として、遅いファイルIOや大きな検索でもserverを使い続けたい。なぜならツールを開くことが既存PTYや終了所有を壊してほしくないから。（AC2, AC3, AC5, AC7）

## スコープ
### 対象
- 現在の認証済み接続と明示PJに固定したフォルダ一覧、UTF-8テキスト閲覧/保存、ファイル名と文字列内容の有限検索。
- PJ・path・file identity・内容versionを確認した競合検出、原子的置換と実際の保存effect/cleanup/unknownの区別、受付済みIO/保存の終了所有。
- served Vueの最小導線。workspaceから開き、フォルダ展開/検索/閲覧/編集/保存/破棄と競合を扱う。未保存の切替・閉鎖を確認し、古い結果で新しい画面のfocusや入力を奪わない。
- 適切な制限・過負荷拒否・診断の秘密非露出、隔離した実server/API/served DOMと実FSでの受入。
### 対象外（上位へ残す）
- Git log/status/diff/graph、ファイル作成/rename/delete、バイナリ/画像/音声editor、完全なIDE。別workで残機能を進める。
- machines/SSH/MCP/操作元agent起動/task.prompt/desktop routingそのもの。固定PJサービスの利用が可能になってから結線する。T7/T8全体の完了とは扱わない。
- TUI/CLIの完成、desktop、残Vueの全体整理、Windows/macOS正式受入/実機/性能/配布。初回引継ぎ/旧format reader/互換API/自動コンバート。

## 機能要件
- server起動cwdでなく現在workspaceの明示PJを対象にする。未設定/未認証/無効ID/古いscopeを拒否し、対象変更・解除・往復・root置換後の古い保存を許さない。
- project内の通常file/directoryだけを有限に扱う。path traversal/絶対path/特殊file/symlink経由の逸脱、Git管理領域や複数hardlinkへの誤書込を防ぐ。許容するpath/リンクの扱いと検索除外をdesignで明示する。
- 閲覧時のversionと現在内容を照合し、変更されたfileの保存は非破壊で拒否する。保存結果の不明/cleanup失敗を無変更や成功と断定せず、結果の再確認で同じ保存を再実行しない。外部writerとの防げないraceは隠さず記載する。
- 一覧/検索/読込/保存の件数・byte・深さ・時間・同時実行と結果保持を有限にする。待ち手の取消で実IOのhandle/namespace leaseや保存結果を失わず、shutdownへ接続する。
- UIはファイルとscope/versionを把握でき、未保存変更を明示する。競合時は編集内容を保持し、明示再読込/破棄で解決する。自動上書き/自動retryしない。

## 非機能要件 / 制約
full/autonomous aidev、rootが実装/一次source照合、重要な状態・権限・保存・所有・protocol taskcheck、cross/fresh final/修正再review、各task local commit、途中push無し。元repo・固定参照は不変更でread-only調査だけ、稼働server/PTY/実state/資格情報に触らない。private HOME/state/PJ/portとfixtureだけで検証する。JS拡張はNode、backendはRust、Vueを維持する。数十fileになる場合はtasksで単層分割。新unsafe依存/独自filesystem抽象を安易に増やさず、既存のcurrent安全な所有/保存機構を調査して使う。

## 完了条件（受け入れ基準）
- [x] AC1: 実認証/current workspace/明示PJに固定して一覧・検索・閲覧・保存でき、無認証/未設定/別scope/変更・解除・往復/root置換に古い要求で作用しない。
- [x] AC2: 実FSでpath逸脱/リンク/特殊file/hardlink/管理領域/無効UTF-8/過大fileを入力し、有限の安全な結果または非破壊拒否を確認する。
- [x] AC3: フォルダ展開とファイル名/内容検索で結果path/一致行/上限到達が分かり、巨大tree/遅いIO/過負荷が既存PTYを停止させず、終了時に所有を回収する。
- [x] AC4: 実読込versionと内容変更/同時保存/target置換を入力し、競合非上書き・正常置換・実effect/cleanup/unknownを区別する。lookup/lost replyで保存を再実行しない。
- [x] AC5: caller取消/PJ失効/停止/通常restartと保存・IOの並行を検証し、accepted処理を実settlementまで所有する。秘密内容やtoken/内部pathを診断へ漏らさない。
- [x] AC6: 実server/current APIとserved Vueで一覧→検索→閲覧→編集→保存/競合の最小導線が動く。遅い結果・取消・未保存確認が現在のscope/入力を壊さない。
- [x] AC7: 重要負対照とexact復元、committed独立targetの恒久smoke、関連回帰、独立点検/cross/fresh finalを通し、残Git/remote/T7/T8〜T13/他OS/正式性能を引き継ぐ。

## 相互作用の受け入れ基準
- [x] AC-I1 開く/閉じる: workspaceのファイル操作から開き、明示閉じる/Escapeで閉じる。未保存時は破棄確認で戻れる。検索から選択したファイルのpathと行を示す。
- [x] AC-I2 確定/取り消し: 編集→保存または破棄を明示し、保存unknownを成功にしない。未保存の別file移動/閉鎖には確認、競合時は入力を保持して明示再読込/取消を選べる。
- [x] AC-I3 キーボード: Tab/Enterで開く→検索/選択→編集→Ctrl/Cmd+S保存→戻るが完結。textareaの通常改行/選択/貼付を奪わず、独自tree keyboardは必要ならresearchで規範を調べる。
- [x] AC-I4 フォーカス: 開くとツール内へ、閉じると現在の起点へ戻す。検索/IOの遅い応答が別入力や別scopeを奪わない。不可視/削除済み起点へ戻さない。
- [x] AC-I5 既存操作: ツール上のキー/ホイール/貼付を既存PTYへ漏らさず、開閉・再描画・保存が既存端末の入力や実行を再送しない。

## 未確定事項 / researchで解消すること
既存SelectedFile/persistのdirectory lease/安全な置換で何を再利用できるか、workspace PJ epochと認証保存のcommit境界、検索の上限/skip/timeout分類、最小UIパターンと既存FocusLeaseの接点を一次source/実probeで確認する。既存外部writerとのrename競合を完全に防げるとの保証は置かない。
