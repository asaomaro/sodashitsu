# 要件: live PTYへ接続する継続端末コア

## 背景 / 課題
親T4は34bbfe6で新規server/HTTP/WS/TLS/CLIを完了。親T5は実PTY/端末/domain mutation/再接続が残る。現端末Sessionはfinite journalで累計4MiB/操作数上限があり、そのまま通常の長時間PTYへ接続できない。PTY capabilitiesには未実装で常にfalseのFD adoption/live handoff宣言が残っており、ユーザーの「互換処理不要」に従って削除する。charterなし。

## 目的 / ゴール
新しく起動したRust管理PTYの出力を、累計出力量によって止まらず有限メモリのnative端末へ継続反映し、分割UTF8/VT、resize/context、唯一のquery応答所有を保って使える状態。Nodeや既存PTYの取り込み機能・宣言を持たない。

## ユーザーストーリー
- US1: 利用者として長時間のshell/agent出力を継続表示したい。累計output量で通常利用を終了させたくないから。（AC1,AC2）
- US2: 利用者としてUnicode/VT/query/resizeを実PTYで使いたい。新規Rust実行環境の日常利用を成立させるため。（AC2,AC3）
- US3: 開発者として旧引継ぎ専用の未実装能力表示も除去したい。新規製品の実際の機能だけを公開するため。（AC4,AC5）

## 対象 / 対象外
native端末への有界byte chunk継続入力、有限grid/history/parser/event、query応答とcontext/resize/borrowed view、実PTYからの継続入力/応答/終了/FD実証、未使用adoption/handoff宣言削除。既存finite Sessionの通常診断/checkpoint機能は通常libraryとして保持するがliveで累計journalを作らない。HTTP mutation/domain保存/reconnect UI結線は直後の親T5次sliceへ。PTYの既存所有/終了核は不用意に変更しない。他OS/正式性能/画像/clipboard/IME全対応は後続。

## 機能要件 / 制約
- F1: 長時間継続入力でcumulated入力/operation journalを保持せず、chunk・grid/history・parser string・query queue・観測copyを有限にする。上限拒否で既存状態を壊さない。実RSSをhard capと主張しない。
- F2: raw bytes/分割UTF8/VTをnative parserで継続処理し、各chunkでlossy変換やUTF8再初期化をしない。通常不正UTF8の回復、OSC/DCS完了/破棄とmetadata上限を維持。
- F3: resize/contextを同じkernelへ反映しnative queryは実PTY所有者のみ送る。replicaは表示状態を追ってもquery queueを持たない。応答overflow等の部分変更はsticky失敗として扱う。
- F4: 起動した所有PTYとの実結合でstdin/query応答/resize/停止/FD解放を確認する。負荷試験は所有fixtureとtempのみに限定しlive process/credentials/元repoは変更しない。
- F5: fd_adoption/live_handoffの未実装宣言と全consumerを直接削除し、aliasや旧capability readerを足さない。通常PTYのTERM=xterm-256colorは端末能力名であり旧Node互換処理として削除しない。
- F6: root実装/一次照合、full autonomous aidev、重要taskcheck/cross/fresh final、各task localcommit、全体完了までpush無し。leaf着地で止まらず次の実server PTY/domain mutationへ。

## 完了条件
- [ ] AC1: 継続端末が累計64MiB超と100万operation超を正常処理し、retainした入力journalがなく、grid/history/queue等の有限条件を確認。
- [ ] AC2: 手製native bytesで全UTF8/VT分割、invalid回復、normal/alternate/history/metadata/resize/context/queryと通常finite facade回帰が成功。
- [ ] AC3: 所有fixtureの実PTYでUnicode/raw/query/resize/終了とFD解放、停止中の逆圧/応答所有の正負を確認。不明/未回収を成功扱いしない。
- [ ] AC4: 未使用adoption/handoff能力宣言を削除し、全producer/consumer/staticとunsupportedOS非成功を確認。旧format reader/Node引継ぎ/互換bridgeなし。
- [ ] AC5: scoped試験と必要な負対照、release/committed外部smoke、独立review/local task着地/docs・親T5進捗記録を揃え、HTTP mutation結線へ継続。他OS/正式性能を未完了で残す。

## 調査へ送る事項
finite Session/kernel/View/EventSinkの共有境界、byte parser/UTF8分割と上限、PTY所有APIとfixture/FD試験の実装アンカー。新core facade/所有境界を触るためresearchとarchitectureを実施。
