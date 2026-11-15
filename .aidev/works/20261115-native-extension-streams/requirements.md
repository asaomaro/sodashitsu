# 要件: native拡張入出力の文字列境界

## 背景 / 課題
利用者は互換性処理を不要と指定した。native親T2の拡張領域から、独立して置換できるstdout行framingとstderrログを先行整理する。現在はNode由来のBOM除去・chunk依存の境界・UTF16 slicing/StringDecoderの再現がある。charterなし。

## 目的 / ゴール
Node/Rustどちらの拡張も標準UTF8/NDJSONでやり取りでき、ログの文字が途中で壊れず、容量がバイト数で明確に制限される状態。通常のプロセス所有・逆圧・停止を維持する。

## ユーザーストーリー
- US1: 拡張作者としてUTF8のNDJSONを送りたい。OSの読み出しchunk分割で受理結果が変わらないから。（AC1, AC3）
- US2: 利用者として日本語・絵文字を含むログを確認したい。文字を壊さず有界に保持できるから。（AC2, AC3）

## スコープ
### 対象
extension-hostのlines/logs、全型consumerとcontrollerのログ容量計算/試験、旧専用比較テストからnative試験への置換、production stream例/line診断smoke/資料/親進捗。
### 対象外
JSON/UTF16 raw value・request/reply・config/approval/state/launch旧登録adapter（親T2の次leaf）、terminal/xtermと共通旧fixture索引（親T3）、実server/Vue/拡張サービス結線（親T4以降）。Node実行自体は継続。

## 機能要件
- F1: stdoutはLF終端のUTF8行、CRLFも許す。空白行を無視し、BOMを除去せず、JSONの解釈は後段へ渡す。不正UTF8を明示する。chunk分割で結果が変わらない。
- F2: 行はバイト数で有界、上限超過は一度だけ通知して次のLFまで捨て、次行から復帰する。未完の末尾を完成行へ救済しない。callerのqueue逆圧責務と受理済packet permit所有は維持する。
- F3: stderrログはUTF8 String、各行バイト数と保持件数で制限する。文字境界を守り、途中のvalid UTF8を継続し、invalid bytesは通常の置換文字で表示する。Node固有decoder/UTF16/孤立surrogateを再現しない。
- F4: 制御文字・方向制御の安全な表示、EOFのtail保存、エラー時の非変更、finishの冪等、Debug非漏洩を維持。controllerの総量/LRUもUTF8の実容量で計上する。
- F5: 全consumerを直接更新、旧API alias/比較fixture参照をnative受入へ残さない。既存processの取消/queue/停止とnative release入口を確認する。

## 非機能要件 / 制約
root実装/一次確認、full/autonomous aidev、重要taskcheck/cross/fresh final、各task local commit、途中push無し。実state・稼働process・元repoは不変更。十数〜二十fileに限定、親T2全体や製品性能を完了扱いにしない。

## 完了条件 (受け入れ基準)
- [x] AC1: UTF8/CRLF/空白/BOM/invalid/partial/上限exact・over/recoveryの行結果がchunk分割に依存せず、旧Node再現を含まない。
- [x] AC2: Unicode/invalid/制御文字/長行/保持件数/EOF/finish/拒否のログ試験が通り、UTF8文字境界・バイト上限・非漏洩を満たす。
- [x] AC3: controller retention/LRUとprocess IOの所有/逆圧/停止の必要なscoped試験が通り、全consumerコンパイル整合を維持する。
- [x] AC4: 旧専用比較をnativeテスト/release smokeへ置換し、committed外部smoke/cross/fresh final/local着地後、残るJSON/config等へ継続する。

## 未確定事項 / 調査
行overflow通知のbyte意味/queue責務、decoder/UTF8境界、ログ実容量の全consumer、process試験とrelease入口を調査で確定する。
