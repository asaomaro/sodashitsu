# 要件: Node.js拡張向けの現在SDK

## 背景 / 課題
native親T7のRust SDKは20261116-native-extension-sdkで着地した。JavaScript拡張の通常実行はNode.jsを維持するが、作者向けの現在SDKがなく、fixtures/process/server-extension.mjsのようにhello/相関ID/stdioを各拡張で手書きする必要がある。ユーザーの「JS拡張はNode.jsで据え置き、Rust拡張も対応」「aidevで全taskを自律完了・各task local commit・最後に履歴をそのままpush」の承認済み方針と、Rust/Nodeを独立workへ分けた前work D2に基づく。charter.mdは存在しない。

## 目的 / ゴール
JavaScriptの拡張作者が公開SDKと小さな実例から現在hostへ接続し、標準JSONの値、並行要求、event、取消/期限、終了の扱いを手書きせず安全に利用できる状態。SDK内の保持と待機は有限で、実行不明を未実行と取り違えず、現在の登録/承認で運用できる。

## ユーザーストーリー
- US1: JavaScript拡張作者として、機能検出・現在要求・eventを扱いたい。通信の手書きによる相関や値の誤りを減らすため。（AC1, AC2, AC4, AC8）
- US2: 作者として、取消・期限・切断後の状態と上限を把握したい。二重実行や無制限な保持/待機を避けるため。（AC2, AC3, AC5）
- US3: 利用者として、Node SDK製拡張をRust SDK製拡張とともに登録・承認・停止したい。実行基盤や権限を変更せず管理できるため。（AC4, AC6, AC7）

## スコープ
### 対象
- 現在NDJSONのhello/要求/結果/診断/eventとNode.jsの入出力を扱うJavaScript SDK、作者向けAPI/型情報・手順。
- 並行callの相関、byte/line/構造/queue/保留/event/期限の有限性、取消/late reply/EOF/明示終了。
- Unicode、標準JSONの整数/float、大きい整数、result欠落とnull等を現在wireで扱う。JavaScriptでの値の表現や対応Node版は調査・設計で明示する。
- 小さい実Node拡張例の実host登録、Rust SDKとの併存、user/project/root/実画面承認・失効・停止/再起動、既存Node実行の回帰。
- scoped test、実Node process/stdio/host、恒久smoke、独立点検/最終review、taskごとのlocal commit。
### 対象外
- Node.jsからBun/QuickJS/Boa等への実行基盤変更。Rust host/SDKの旧wireへの適応、初回移行/互換reader/converter。
- 旧JavaScript挙動や旧SDKとのbyte一致。未知版/不正shapeを救済する処理。
- 拡張への管理資格情報や画面grantの付与、NDJSONでの自動承認/管理要求。
- 新たな業務service provider、配布package pack/install・registry publish、Vue/CLI/TUI/desktop/mediaの残機能。親T7以降に未完了として残す。
- 他OS実機・正式PSS/CPU/latency受入。試験できたNode/OSの範囲だけを報告する。

## 機能要件
- 現在のhello/version/run/登録/機能情報を検証し、SDK自身が生成した相関IDでrequest/resultを対応させる。errorとeventを通常成功へ変換しない。
- resultの欠落と明示null、標準JSONのUnicode/数値を区別し、大きい整数を黙って丸めない。raw/paramsや任意error reasonを自動diagnosticsへ転写しない。
- stdoutの単独writerとstdinの単独readerを持ち、IOの逆圧で無制限にqueueを伸ばさない。SDKが保持する未処理/保留/未読データと、解決済みPromiseの値等を呼び出し元が保持する分を区別する。
- 呼び出し元の取消/期限を扱い、送信前と送信開始後の不明を区別する。自動再送せず、遅延/未知/重複replyで別要求を解決しない。
- EOF/異常/明示終了で待機を解決し、SDKが所有するlistener/timer/書出し/入出力の終了を追跡する。Nodeのstream終了、stdioの占有解除、OS FD close、実hostの仕事取消を混同しない。process.exitで終了を偽装しない。
- 実例は現在のfeatures/panesと通知を使い、未提供serviceは現在のunsupported等として扱う。SDKに新しい実行権限を持たせない。

## 非機能要件 / 制約
full/autonomous aidev。rootが実装・一次source照合、別contextは内部文書/重要task/cross/fresh finalの点検。各task local commit、途中push/PRなし。元repo/固定参照/稼働環境/実state/資格情報は不変更、隔離fixture/state/portだけを使う。既存Node runtime/Rust SDK/hostを保ち、作者向けSDKのためだけに不要なruntime・ネイティブbridge・依存や常時pollを増やさない。encoded budgetと実heap/PSSを混同しない。

## 完了条件 (受け入れ基準)
- [x] AC1: 公開JavaScript APIで現在hello/run/登録/available featuresとrequest/result/error/eventを扱い、標準JSONのUnicode/整数/float・大整数・欠落/nullを明示した表現で運べる。
- [x] AC2: 送受信/行/構造/保留/event等の上限と逆圧を検証し、要求の交錯・IDの取り違えやSDK保持の無制限化を起こさない。呼び出し元が取り出した値の保持範囲も文書化する。
- [x] AC3: 呼出側取消/期限/遅い応答/EOF/異常/明示終了で未送信と実行不明を区別し、listener/timer/IOの所有を終端まで保持する。自動再送や単なる観測終了でのhost仕事取消成功を主張しない。
- [x] AC4: SDK製Node実例を実hostへ現在登録し、実往復・event・失敗・停止/通常restartとRust SDKとの併存を確認できる。
- [x] AC5: 不正UTF8/JSON/重複key/構造・上限/不正hello・shape・IDを成功にせず、秘密・params・任意reasonを自動diagnosticsに漏らさない。旧wire/旧登録のreaderや救済を追加しない。
- [x] AC6: 通常のuser/project登録・実画面接続による承認/有効・失効管理・root限定がNode SDK製拡張でも機能し、SDKが管理権限を得ず、現在未提供のserviceを広告しない。
- [x] AC7: scoped/static/実Node process・stdio/実host、既存Rust/Node関連回帰とcommitted外部smoke、独立最終review/必要な負対照・修正再点検を通し、対応Node/OSと未検証範囲を明記する。
- [x] AC8: 作成・利用・登録・実行・取消/終了・エラー/上限と型の利用手順/実例を揃え、Node runtimeの方針と親T7の残package/services等を未完了のまま継続する。

## 未確定事項 / 確認したいこと
Node標準stream/stdioの終了と逆圧、取消通知・listener/timer、厳密JSON/大整数の表現、利用可能なNode版・依存/配置をrootが一次code/docs/実probeで調べる。Rust SDKの同じwireを使うが、Rust FutureとNode Promiseの所有を同一視しない。既承認方針内は自律判断し、新しいユーザー判断が必要な場合だけ確認する。
