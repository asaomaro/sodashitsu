# レビュー記録

## タスク点検ログ

T1独立Terra R1：source/HTTP/現在WSの差分を正確性・規約で点検。`CHECK: ok` / `FINDINGS: 0`、CLI記録済み。T2のUI結線や通常配布子の実動作は未受入として引き継ぐ。root初稿の一次点検とコンパイル修正を独立件数に混ぜない。


T2独立Terra R1（2件、CLI記録済み）：
- [must][conv:-] `view/tab/file_transfer.rs:902,1067` SSH source/chunk失敗時に開始済みstageへcancelを送らず、途中ファイルと枠がhold期限まで残る。 / 対応: 同じT2で共通cleanupへ修正する。
- [should][conv:-] `view/tab/file_transfer.rs:866` beginのhold_ms固定20000が確認時刻からの残り期限を反映しない。 / 対応: 残り単調期限を使う。

T2 R1の2件を修正し、R2は `CHECK: ok` / `FINDINGS: 0`。取消はsource/chunk失敗と同一WSの画面切替へ適用、hold_msは単調な残期限から取得する。rootの追加点検/実assert失敗はprimary-notes/test-resultに分け、独立件数へ含めない。T3で実通常local/SSH二件と最終sourceEOF後保存replyを必ず確認する。

### T3実経路で見つけたT2追加修正（cross/最終点検への持越し）

- 通常配布pairの実PTYで、確認後Preparingのまま期限になる不具合を検出。復帰frameのACK後Returningのwitness公開が欠けていたため、finish_switchと先行イベント解消後の再描画を修正（5797b35a）。新Viewer試験はACK前の未予約、ACK後予約→recheck、別run拒否、先行イベント中の未公開を確認する。
- 主担当の実行でTUI342件成功、修正3行を外した負対照はwitness assertで実際に失敗、ソースbytes/mode完全復元と保存済み同一fixed binaryでexact/全342件再成功。T2点検はR2まで実施済みのため、架空のR3は追加せずcrossと新規独立最終reviewの対象にする。実TTYの修正版再試験はまだであり、この記録を受入とはしない。

- T3実TTYで保存2件後にFile input pendingのままとなる表示不具合も検出。ACK/既知拒否後の明示redrawへ修正。343件成功、新規試験は修正除去でheading assert実失敗、復元後同fixed binary再成功。T2R3は追加せずcross/新規最終点検でこの追加差分も確認する。

- D12追加差分: 非file状態の復帰証拠/owner付き延期、FileChanged内部通知とpaused/historyでの処理、file進行時の見出し変更だけの描画をcross/独立最終点検に含める。346件成功/復帰公開限定への負対照実assert失敗/同fixed346再成功。normal配布容量とgate類は未検証のため未受入。T2作者の追加未計画調査0。

- D13追加差分: SSH最大4pipeline、source一件ずつ、全ACK後commit、reqごとのoffset、空ファイル、取消とlateACK退役をcross/独立最終点検で確認する。347件成功、実SSH同一境界の再測定はまだ。

## cross R1（2026-12-04）
- [should][conv:-] crates/tui/src/view/tab/file_transfer.rs:256 接続交代後の表示専用結果が所有者情報を持たず、別pane/runのCtrl+Rへ旧結果を表示する。設計の同じ所有者の結果という制約に反する。/ 対応: T3結合検証中のT2局所修正へ戻し、所有者束縛・試験・負対照後cross R2と独立最終で確認。

## cross R2（2026-12-04）

CHECK: ok
FINDINGS: 0

別contextのTerraが8149356fの所有者制限と関連する境界を再点検し、R1解消・変更差分の追加指摘なし。最終レビューはこの点検と別の新しいcontextで実施する。

## ラウンド1：新しいcontextの独立最終レビュー

実装・taskcheck・cross・debugと異なる新しいTerra mediumがbase5a112c40からproduct8149356fまでの全work差分と現在の正式証拠を点検した。CHECK: ok / FINDINGS: 0（must0/should0/nit0）。要件・価値・正確性・規約・保守性、source回収とHTTP/SSH/ACKの寿命、8192bytes予約と包み、SSH最大4と相関退役、期限・取消・結果不明・旧入力隔離・D18の所有者付き詳細を確認。外部一次資料の照合と実行はrootが担当し、reviewerは静的読取のみ。

AC1〜5、AC-I1〜5、AC6の実TTY・SSH・外部worktree正式スモークには記録の裏付けがあり、この独立最終をもってAC6のレビュー条件も充足。非LinuxやWaylandの再試験、全分岐の逐行証明や一般性能保証へ主張を広げない。cross R1のshould1は修正・負対照・同一正例再通過・cross R2で解消済みであり、最終レビューの指摘件数へ混ぜない。

複数責務と非自明な所有・状態遷移を跨ぐためwalkthrough.mdを追加する。
