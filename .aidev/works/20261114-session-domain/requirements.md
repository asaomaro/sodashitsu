# 要件: 保存セッションのdomain互換

## 背景 / 課題
Rust全移行の親T6（T1/T2依存充足）へ進む。現在は共通persistのみでsession.jsonのdomain境界が無い。利用者は既存workspace/tab/paneと設定を引き継ぎたい。charterなし。

## 目的 / ゴール
保存セッションの読み取り・正規化をRustで提供し、既存形式を黙って欠損・再採番せず後続serverで利用できる状態にする。

## ユーザーストーリー
- US1: 利用者として以前の保存を読みたい。作業場所・ID・並び・拡張ビューを引き継ぎたいから。（AC1, AC2）
- US2: 利用者として壊れた保存を一貫して検出したい。後続復元で不意に壊れたり実状態を書き換えたりしないため。（AC2, AC3）

## スコープ
### 対象
schema1のsession文書を読む純粋domain API、関連layout/plugin/view/assistant bindingの形と正規化、互換fixtureとrelease入口、資料・親T6部分進捗。
### 対象外
実state読書き/起動復元、domain mutation、認証/HTTP/WS、他store、PTY連携。保存IOは既存persistと後続で結合する。親T6全体は閉じない。

## 機能要件
- F1: frozen SessionFileDataSchemaと関連schemaのaccept/reject/default/unknown key/transformを維持する。IDは保存値を保持し、一般IDへ新UUID制約を後付けしない。新規entity生成は今回無い。
- F2: groups欠落を空配列へ、壊れた任意sidebar layout/repoGroupsのみ捨てる扱い、view/display anchorの参照整合、assistantの厳格所有情報を維持する。
- F3: 不正JSON/型/必須値/関連enumを拒否し、エラーへ入力の秘密情報を埋め込まない。有界入力/再帰の限界は明示し、限界内の原典比較を検証する。
- F4: APIは純粋で自動修復/再採番/実プロセス起動/ファイルIOをしない。callerは成功値だけを後続復元へ渡せる。

## 非機能要件 / 制約
Node拡張/Vue/Python維持。元repo/frozen/稼働server/実stateを不変更。一次ソース照合はroot、aidev全工程/autonomous、重要taskcheckとfresh最終review、task別local commit、全移行完了までpush無し。

## 完了条件 (受け入れ基準)
- [ ] AC1: rootがfrozen primaryを確認し、関連schemaを含む受理/拒否/正規化の比較corpusを捕捉する。旧ID/未知key/default/全関連enum/文字列制限/参照整合を含め、入力source hashとexact成果物を記録。
- [ ] AC2: Rust domain APIがcorpusの結果と一致し、入力/再帰予算の超過は安全に拒否。原典が許容する範囲との差を明示。公開利用例・有効/無効の回帰を提供。
- [ ] AC3: 重要taskcheck/cross/適切なworkspace checks/release外部smoke/fresh最終reviewと修正再reviewを通す。各task local commit、親T6未完了を記録して次taskへ進む。

## 未確定事項 / 調査
関連schemaのUUID/Unicode長/regex/transform、JSON重複key/数値、原典非export schemaの副作用無し実行方法、bounded validatorとtyped表現の選択をresearchで確定する。
