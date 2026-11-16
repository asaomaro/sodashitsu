# 要件: 拡張がpaneへ出す面と実画面の操作

## 背景 / 課題
native親T7の現在パッケージ導入管理はc6efa7aで受入済み。Rust/Nodeの拡張は実serverで動くが、製品Portsはext.features/ext.panesだけで、表示などの業務service routingは未完了である（native controller/ports.rs::NoServices、server/runtime/extensions/control.rs::ScreenPorts）。利用者は全機能Rust移行をaidev/full/autonomousで継続し、各task local commit・途中push無し・最後に履歴維持pushを指示している。charter/backlogは存在しない。本workは親T7/T8/T13のうち、拡張所有の表示と必要な実画面接点を対象にする。

## 目的 / ゴール
RustまたはNodeの拡張が許されたpaneへ内容を表示し、利用者が安全な隔離と明確な持ち主の表示のもとで読み、操作を拡張へ返せる状態にする。停止・失効・範囲変更・再接続でも古い起動の面や操作を引き継がず、有限な資源と現在の権限で扱えることを確認する。

## ユーザーストーリー
- US1: 拡張作者として、paneへtext/Markdown/HTMLや許可されたscriptのパネル・帯を出し、更新・閉鎖・一覧・データ送信を行いたい。端末本文を汚さず制作やエージェント処理の状態を示すため。（AC1, AC2, AC3）
- US2: 利用者として、持ち主と実行許可が分かる面を読み、操作・たたみ・閉鎖をキーボードでも行いたい。通常の端末入力や別paneを妨げずに拡張と作業するため。（AC3, AC4, AC-I1〜AC-I5）
- US3: 利用者として、現在のproject承認・scopeとscript実行の許可を守り、失効した起動の内容や操作を回収したい。別projectや別拡張の内容・権限を取り違えないため。（AC2, AC3, AC5）
- US4: 保守者として、入力・本文・出来事・待機・送信・終了の所有と上限を確認したい。過負荷や取消で孤児処理や無制限の常駐データが増えず、実Rust/Node/server/Vueで使えることを確認するため。（AC5, AC6, AC7, AC8）

## スコープ
### 対象
- 拡張が所有するpaneごとのpanel/bandの作成・置換・一覧・閉鎖、text/Markdown/HTML/script-htmlの内容、title/size/TTLと必要な基本配置・たたみ・dismiss。
- 現在起動単位の所有、user/projectの実pane範囲、script-htmlの登録allowと利用者が明示するserver設定、同runの面への有界なデータ送信と利用者操作/閉鎖の出来事。
- Rust backendの実サービスと現在の認証済画面への配信、Vueの実表示・隔離・操作。必要な現在設定の通常保存/復元と設定操作も含む。再接続は現在の面を読むが、終了したrunの面を復活させない。
- 入力/内容/面数/総量/頻度/出来事/送信/観測の有限化、受理済み操作・取消・失効・終了/cleanupの所有、実Rust/Node SDKと実browser、恒久smoke/手順。
### 対象外（後続taskへ残す）
- 外部CLIのdisplay命令・pane.sockの認可・TUI専用描画はnative親T8/T9。artifactファイルHTTP表示、plugin app.register/result、agent-start、desktop-agent、remote等は別のT7/T8/T10 feature workへ続ける。
- 浮いた窓/全方向D&D/全レイアウト・モバイルの高度な配置と全設定UIはT13で完成する。本workでは実際に提供できた機能だけを広告し、未提供をstubで成功させない。
- 旧Node形式/初回引継ぎ/互換reader/旧HTMLやJS quirksの再現/自動コンバーター。現在の拡張通信と機能を直接定義する。
- 作者署名/OS sandbox/任意のファイル・外部URLをserverが取得する仕組み。他OS実機・正式PSS/RSS/CPU/latencyの受入はT11。

## 機能要件
- 有効で承認済みの現在runだけが実際のpane範囲に面を作り、自分の面だけを読み/更新/送信/閉鎖できる。別ownerの同名を上書きしない。idは新規UUID、作者のnameは区別する。対象外paneは存在しないpaneと同じ扱いにする。
- 作成/更新の内容とmetadataが対応し、無効入力・上限超過で以前の面や他ownerを破壊しない。古い版の本文/操作/配信が新しい面へ混入しない。TTL/利用者dismiss/pane閉鎖/run停止・失効/範囲変更は一貫した回収を行う。
- 機能広告と結果は実装/権限/現在設定を反映する。script-htmlは登録allowと利用者の明示的なserver許可がともに必要で、既定では実行しない。許可の解除は既存script面と保留中の送信/操作にも反映する。拡張に管理資格情報や画面grantを与えない。
- text/Markdown/HTMLは意図せずscriptを動かさず、script-htmlも主画面/認証情報/他paneのDOMにアクセスしない。URL/資源読込・親とのメッセージ・navigation/focusの許可を明示し、別frame/古い面からの偽操作を受け入れない。
- 実画面だけが本文を取得してrendererとして扱われ、通常の一覧・配信・ログへ本文や操作データを不必要に複製しない。遅い/切れた画面のために無制限の送信や待機を残さず、再接続時に現在の面へ収束する。
- ユーザー操作はその時点の認証・接続・pane・owner/run/版を確認して配送する。結果不明の操作を自動再送しない。run回収中に遅いhandlerが面を再作成したり、取消で受理済みside effect/cleanupの所有を失ったりしない。

## 非機能要件 / 制約
rootが実装と一次source/外部仕様照合を担当。full/autonomous aidev、重要taskのtaskcheck、crossとfresh final/修正再reviewを通し、各task local commitする。元repo/固定参照/稼働server・PTY/実state・資格情報は不変更、試験は明示private fixture/state/HOME/portのみ。旧挙動のbyte一致を受入条件にせず、標準UTF8/JSONと現在機能を検証する。encoded budgetとheap/PSSを混同しない。既存の実ScreenPorts/権限/失効/leaseとpane・フォーカス・逆圧の所有を維持する。数十fileを超えるなら調査後に高結合の割れ目でsubtask化し、結合を親で受入する。

## 完了条件（受け入れ基準）
- [ ] AC1: 実Rust/Node拡張からpanel/bandの作成・更新・一覧・閉鎖と宣言したformat/title/size/TTLが動き、機能広告と結果が一致する。
- [ ] AC2: user/project/current runのpane範囲とownerを維持し、別root/別owner/旧run/無効入力/過負荷で他の面を上書き・操作・読取できない。
- [ ] AC3: script-htmlの二条件と既定無効・設定の通常保存/復元・現在解除が機能し、非script形式/隔離frame/メッセージ・URL制限が実browserで検証される。
- [ ] AC4: 実served Vueで内容/owner/基本配置とたたみ・閉鎖・操作/受信データを確認でき、再接続で現在面へ収束し、既存pane/入力/IME/focusを壊さない。
- [ ] AC5: TTL/pane閉鎖/run停止・失効/範囲変更/設定解除と遅いhandler・取消・受理済み操作/cleanupの実所有を確認し、回収後の再作成・越権配信・自動再送がない。
- [ ] AC6: 数/byte/深さ/頻度/出来事/観測/待機に明示的な上限と過負荷結果があり、遅い/切れたrendererや拡張を実際に扱って無制限な保持を防ぐ。本文・題・操作データを診断ログへ流さない。
- [ ] AC7: static/scoped純粋・実server/SDK・実browserと必要な負対照、committed外部smoke、重要taskcheck/cross/fresh finalと修正再reviewを通し、未検証OS/正式性能を明記する。
- [ ] AC8: 作者・利用者の現形式/許可/操作/停止・不明時/制限の手順とnative親進捗を更新し、残T7/T8/T9/T10/T13へ止まらず継続する。

## 相互作用の受け入れ基準
- [ ] AC-I1 開く/閉じる: 面は実際のsetで表示し、利用者は名前付きのたたむ/開く/閉じるボタンを使える。閉じた面は明示的な新setなしに復活させない。設定は現在画面から開閉できる。
- [ ] AC-I2 確定/取り消し: 設定の変更は明示確定し、取り消しでは現在値を変えない。受理済み操作は閉じても勝手に再送しない。確認前にscope/接続が変われば再確認を求める。
- [ ] AC-I3 キーボード: Tab/Shift+Tab/Enter/Spaceと必要なEscapeで設定・たたみ・閉鎖・宣言した面の操作を完結できる。利用不能な操作も理由を読める。
- [ ] AC-I4 フォーカス: 新しい面や更新で端末から自動的にフォーカスを奪わず、設定を開けば内部へ移し、閉じれば生存する元の操作へ戻す。面の回収で消えた要素へ遅いcallbackが戻さない。
- [ ] AC-I5 既存操作: 面/設定内のキー・wheel・pasteをPTYへ漏らさず、他pane/IME/terminal selectionの所有を壊さない。狭い画面でも内容と閉じる操作に到達できる。

## 未確定事項 / 確認したいこと
rootがresearchでAuthorityの同期guard/停止・scope回収、serverの実接続/本文配信/受理所有、現在設定storeの置き場所、HTML/Markdown/frame隔離と操作・focusの規範、有限予算と低結合の分割を確認する。実装方式・上限値・DTOはdesignで決める。既承認の全機能移行と通常操作の範囲内は自律判断し、形式・機能の未提供を互換処理や固定true adapterで隠さない。
