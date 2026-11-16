# 要件: Rust拡張向けの現在SDKと実例

## 背景 / 課題
native-sodashitsu T7では拡張host・登録保存・認証管理とVue editorまで完成した。Rust/Nodeの実peerはfixtureで動作するが、作者向けに現在のNDJSON/hello/結果/eventやstdioの所有・上限を扱うRust SDKがなく、fixtureの手書き処理を各拡張へ複製する必要がある。charter.mdは存在しない。

## 目的 / ゴール
作者がRust製の拡張を、公開した現在のSDK/APIと小さな実例から実装し、現行hostへ通常登録して使える状態。入力・待ち・結果・イベント・終了が有限で、切断や期限を再実行/取消成功と誤認せず、未対応serviceを利用可能と偽らない。

## ユーザーストーリー
- US1: 拡張作者として、Rustでstdio/framing/hello/要求と応答を手書きせず呼び出したい。拡張の処理に集中するため。（AC1, AC2, AC4）
- US2: 作者として、並行要求やevent、期限/切断/終了時の結果を正しく受けたい。相関IDや実行結果を取り違えたり二重送信したりしないため。（AC2, AC3, AC5）
- US3: 利用者として、SDK製拡張を現在の登録・承認・有効管理で起動/停止したい。新しい特権や旧設定を介さず運用するため。（AC4, AC6, AC7）

## スコープ
### 対象
- 現在NDJSONのhello/結果/診断/event、request/params/IDの相関と有限なstdioの所有を扱うRust用SDK。
- 読取/送信/保留要求/イベント/期限/EOF/明示終了、malformed入力の扱いと公開されたエラー。
- 実serverへ通常登録して起動するRustの小さい拡張例と作者向け手順。現在提供する機能（ext.features/ext.panes等）を確認し、他は現在のunsupported等として扱う。
- scoped unit/実stdio/実peer・既存host関連回帰、恒久smokeと独立review。
### 対象外
- Node用SDKは次の独立aidev workで扱う。両言語同時はcodec/actor/stdio/例/実peerを合わせ約28–34filesとなるため、単独で検証・deliver可能な言語境界で分ける。native親T7ではNode SDKを未完了として維持する。
- JS実行基盤の変更（Node.jsを維持）。Bun/QuickJS/Boaへのruntime差替えや互換層を作らない。
- 旧NDJSON/旧登録形式・初回引継ぎ・本体converter、旧JSのquirk再現。
- 新たな管理権限や偽screen grant、NDJSONからの登録編集/自動project承認。
- package pack/install/配布registry、業務service provider/専用view、残CLI/TUI/desktop/media等。native親T7以降の残taskを消さない。
- 正式性能/他OS実機受入、公開registryへのpublish/push。

## 機能要件
- 現在のprotocol version/helloと利用可能なmethods/eventsを確認し、正しいrun/登録の情報を取得できる。旧version/別形を推測して救済しない。
- 通常の要求/応答とeventを分け、欠落resultと失敗errorも現在契約で扱う。要求IDを同じ接続で取り違えたり再利用したりせず、並行または待機中のeventでも対応を保つ。
- 書出しは一つのownerを通し、framingが交錯しない。stdinのread ownerも一つにし、byte/行/depth/node/queue/保留/timer等を有限にする。入力が上限を超えた後に無制限に蓄積しない。
- caller取消や期限後も、既に書出しへ入った要求が未実行と断定できないことを区別し、自動再送しない。後着reply/eventの処理で別要求を完了させず、permitやIDの所有を失わない。
- EOF/不正protocol/明示shutdownは待機要求を放置せず解決し、reader/writer/timerを所有して閉じる。code実行の停止やserver側accepted処理の取消を、SDKの観測終了だけで成功扱いしない。
- APIの診断やDebugへ資格情報/行本文/params等を無条件出力せず、stdoutはNDJSON専用、通常の作者ログはstderrとする。
- 不正JSONやencoding、壊れた行を通常の成功結果へ黙って変換しない。正しいUnicode・標準JSONを現在の意味で運ぶ。
- 実例は現在hostの機能検出を行い、実在するRust programとして登録・承認・有効/停止・通常restartで動く。未提供の業務serviceをSDKだけで実装済みと見せない。

## 非機能要件 / 制約
full/autonomous aidev、各重要taskの独立点検と全cross/fresh final。rootが実装・一次source照合を行う。各task local commit、途中push/PRなし。元repo/固定参照/実server/実state/実資格情報は不変更。既存protocol/coreの共有を優先し、旧wire adapterを足さない。軽量な拡張基盤のため不要な新runtime/依存を増やさず、上限を実PSS保証と混同しない。

## 完了条件 (受け入れ基準)
- [ ] AC1: Rustの公開APIから現在hello/available features/run情報、通常request/result（result欠落も含む）/error/eventを扱え、現在wireに接続できる。
- [ ] AC2: byte/行/構造/送信/保留/event等の上限と逆圧が明示され、要求IDの衝突・交錯・別replyの完了を起こさない。分割UTF8や大きい入力でも有界。
- [ ] AC3: caller取消/期限/遅いreply/EOF/異常/明示終了で待機とIO/timerの所有を保ち、未実行・実行不明を区別する。自動再送せず、後着replyを別要求へ渡さない。
- [ ] AC4: SDKを使う実Rust拡張例を隔離した製品serverへ現在形式で登録し、ext.features/ext.panes等の実往復・event・失敗・停止/restartを確認できる。
- [ ] AC5: malformed UTF8/JSON/unknown version・shape・不正値/上限を成功にせず、秘密やpayloadを自動diagnosticへ漏らさない。旧wire/旧登録を読む経路を追加しない。
- [ ] AC6: 実例は通常のuser/project登録・承認・有効/失効管理を使い、SDK経由で管理権限を得ない。現在提供しない機能をfeatureとして偽らない。
- [ ] AC7: Rust scoped/static/実stdio/実peerと既存Node runtimeの関連回帰、committed外部smoke、fresh finalと必要な負対照/再点検を通す。他OS/正式性能の未検証を記録する。
- [ ] AC8: 作成・登録・実行・終了・エラー/上限の利用手順とサンプルを揃え、通常Node拡張の実行を維持し、native親T7の残Node SDK/package/services等を未完了のまま継続する。

## 未確定事項 / 確認したいこと
researchで現在のhello/event/result wire・既存parser/queue/permit/終了の契約・Rust依存と実Rust/Node fixtureをrootが一次codeで確認する。Rust SDKの同期/非同期API、保留IDと期限/終了・eventのqueue方針、適切なmodule/task分割をdesignで確定する。既承認方針内で自律判断し、利用者の新しい方針判断が必要な場合だけ確認する。
