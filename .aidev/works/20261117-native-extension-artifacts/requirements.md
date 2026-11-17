# 要件: native拡張の成果物HTTP配信

## 背景 / 課題
拡張の表示とアプリ、公開操作は現在のRust版で使えるが、制作フォルダにある大きなHTML等をNDJSON本文へ載せず表示する機能は未提供。任意pathをHTTPで公開すると、別プロジェクトや資格情報への読み出し、終了した拡張の公開の残留を招く。

## 目的 / ゴール
承認済みの実行中拡張が、利用者の現在のアプリ／追加viewに結び付いた明示プロジェクト内の一つの成果物を選択して表示できる。大きいファイルを全量JSON／メモリへ読み込まず、所有失効や変更を検出してアクセスと資源を回収できる。
PJ charterは無い。出自は全機能native移行指示と20261115-native-sodashitsu T7、前提は20261116-native-plugin-applications。

## ユーザーストーリー
- US1: 制作拡張の利用者として、大きなHTML／テキスト／画像をアプリの中で確認したい。なぜならファイル全量を拡張の通信へ載せず成果を確認できるから。（受入: AC1〜AC4、AC-I1〜AC-I5）
- US2: 管理者として、拡張の停止や対象変更後に成果物の公開を残したくない。なぜなら以前の対象を知るURLから読み出しを続けられたくないから。（受入: AC2、AC3、AC5、AC6）
- US3: Rust／JavaScript拡張作者として、現在の同じ契約で開く／閉じると失敗を扱いたい。なぜなら実行言語で権限や資源の寿命を変えたくないから。（受入: AC1、AC5、AC7）

## スコープ
### 対象
- 実run／現在許可／appまたはviewの現在bindingと明示projectを確認した、単一通常ファイルの選択と短命HTTP参照。HTML、UTF-8テキスト、PNG画像。
- 現在のRust／Node拡張契約とSDK例、既存script表示内での成果物表示。HTTP GET／HEADとストリーム、期限・close・停止・対象変更・変更検知の失効と回収。
- 有限の開いたファイル／配信／保留IO、隔離ヘッダー／CSP／現在HostとOrigin、作者本文やpath/tokenを漏らさない診断、実SDK／servedブラウザ／HTTPの結合。
### 対象外
- 任意directory公開、任意URLのproxy、一般ファイルブラウザー、upload／編集、任意MIME、音声／動画のrange配信。これらの別業務providerは上位workへ残す。
- task／desktop routingと上位T8〜T13。旧Nodeの保存／初回引継ぎ／旧stampの互換reader。OS sandbox保証、WebRTC等も含む全ネットワーク経路の遮断保証、未測定の性能改善保証。

## 機能要件
- 成果物を開く際に実run、現在のscript表示許可と設定、対象paneと現在のapp／view binding、明示projectを検査する。署名の無い文字列ownerやpathだけを権限としない。
- 選択したproject内の一つの通常ファイルを扱い、外部path・symlinkによる逸脱・特殊ファイル・不正／古い選択を拒否する。検査したfile identityと配信対象を一致させる。
- 参照は推測困難・有限寿命とし、所持者が読むbearerである限界を明記する。別ownerによるcloseを許さず、終了／無効／再登録／対象消失／project変更／許可変更／期限／shutdownで失効する。
- HEADは内容を送らず、GETは全量保持せず選択済みファイルを配信する。変更検出を成功として隠さず、新しく開き直す必要を知らせる。遅い読者／取消／失効後のIOにも有限な所有を持つ。
- HTMLは本体や他の資格情報へ触れないopaqueな隔離内で表示し、通常のHTTP・WebSocket通信／任意本体frameをCSPで制限する。WebRTC等の全経路遮断までは保証しない。artifact対応のために本体や通常表示のCSPを全解放しない。
- Rust／Nodeの作者に同じ現在契約を提供し、不要な旧互換fieldを持たない。IO受付後のcaller取消でhandleや処理の所有が宙に浮かない。

## 非機能要件 / 制約
full/autonomous aidev。root実装／一次照合、重要taskcheck／cross／fresh final／修正再review、taskごとのlocal commit。元repo・固定参照・稼働server／PTY・実state／資格情報は不変更。試験はprivate state／HOME／portだけ。Nodeは通常JS拡張に維持する。現Linux実装の他OS制限は明記し、実機や正式PSS／CPU／latencyは未測定のまま合格としない。資源の数／byte／同時実行／期限をdesignで数値化する。数十file見込みならtasksで分割する。

## 完了条件
- [x] AC1: 実Rust／Node拡張で許可された現在binding／projectの単一成果物を開閉できる。偽run／別owner／別scope／無許可／未binding／非projectは失敗し、参照を発行しない。
- [x] AC2: traversal、外部symlink、open前後の置換、特殊ファイル、古い選択を入力に、project外や別identityを配信せず、待機IO／handleを回収する。
- [x] AC3: close／停止／無効／登録更新／binding消失／project変更／許可変更／期限／shutdown後の参照が失効し、queued／active／caller取消の資源にも回収根拠がある。
- [x] AC4: GET／HEAD／不正method／不正pathと大きな成果物を実HTTPに通し、本文・長さ・型・隔離headerが正しい。大きさに比例した全量保持をせず、slow／cancel readerを有界に扱う。
- [x] AC5: 現在の数／byte／同時実行／頻度／期限の上限と過負荷、変更／IO失敗を検証し、非破壊拒否／結果区別／回収を確認。path／token／作者本文／資格情報を診断へ漏らさない。
- [x] AC6: 実servedブラウザで現在script appから成果物を表示でき、本体DOM／別成果物のfetch・子frame／通常のHTTP・WebSocket通信／本体APIへの隔離を確認する。既存terminal／display／app入力所有を維持する。
- [x] AC7: 実Rust／Node SDK・現在Authority／native HTTP／served Vueの結合、重要負対照／exact復元、committed外部smoke、独立点検／最終reviewが通る。残機能／他OS／正式性能を進捗へ引き継ぐ。

## 相互作用の受け入れ基準
- [x] AC-I1 開く／閉じる: 作者例の名前付き操作で選択した成果物を開き、閉じた参照は再利用できない。開く失敗を空の成功画面として扱わない。
- [x] AC-I2 確定／取り消し: 操作対象は現在bindingに固定し、不明なopenを自動再送せず、取消／対象変更で新たな表示を復活させない。
- [x] AC-I3 キーボード: Tab／Enter／Spaceで作者例の開閉を行え、既存のframe退出キーで本体へ戻れる。成果物内の入力を端末へ送らない。
- [x] AC-I4 フォーカス: 開閉と遅い応答で新しい利用者focusを奪わず、破棄したframeへ戻さない。隔離された成果物のfocus制限を明記する。
- [x] AC-I5 既存操作: 成果物のkey／wheel／pasteがterminalへ漏れず、通常app／追加view／表示の操作と購読を壊さない。

## 未確定事項 / 調査で確定すること
現在Source／Authority／app bindingとファイルIOの接点、stamp等の現在契約、openの取消と遅いIO所有、active streamの失効、opaque scriptからHTTP成果物への限定CSPと通信隔離、SDK／browser例の割れ目をresearchで一次照合する。利用者による製品方針変更が必要な事案は現時点で無い。
