# 要件: 端末問い合わせ応答とメタデータの互換

## 背景 / 課題
全Rust移行をfull/autonomous aidevで進め、taskごとlocal commit、全task完了までpushせず継続する利用者方針に従う。charterは無い。親20261114-rust-migration US2/US6、AC5/AC13/AC16、T3の次slice。依存20261114-terminal-attributes-modesはc071a1aで段階受入済み。現在の有限Sessionは92case×2幅profile各87一致、問い合わせ応答5caseが既知差。title/progress/cwdのfixtureも採取済みだがRustの型つき状態へ未移植。

## 目的 / ゴール
- 端末プログラムが問い合わせた情報を既存契約どおり取得でき、余分なnative応答や重複応答を受けない状態。
- 通知や作業場所に使うtitle/progress/cwdが、同じ制御列に対して既存と同じ値・更新規則で観測できる状態。
- 部分入力や内部checkpointからの復元で応答が再送されず、未処理応答とメタデータが正しく継続する状態。

## ユーザーストーリー
- US1: 端末の利用者として、エージェントが端末サイズ・色・明暗等を問い合わせた後も正しく動作してほしい。応答の差や重複が表示や対話の誤りになるため。（AC1, AC2, AC3）
- US2: 端末の利用者として、title/progress/作業場所の表示が実際のプログラムに追従してほしい。作業の識別と新しい端末の場所の引継ぎに使うため。（AC1, AC4）
- US3: 保守者として、parser/kernelとの互換境界と資源制御を追跡したい。将来のlive/PTY接続で安全や互換性を失わないため。（AC3, AC5, AC6）

## スコープ
### 対象
- frozen Mirror/TUIの応答所有・query handler/未応答規則、title/progress/cwd、明暗変更通知をrootが調査し固定入力・期待値へ記録する。
- 有限Rust state層の互換問い合わせ応答、設定値の提供と変更、型つきメタデータ観測・reset/checkpointの振る舞い。
- 既存92caseを保ち、問い合わせ5caseの残差を解消する。path34case等の関連入力と分割/復元/異常/境界を比較し残る制約を明記する。
- parserの既定動作保持、所有sourceの監査・資源制御、release起動確認、独立点検、local着地。
### 対象外
- 継続live inputの資源設計、ANSI snapshot/history wire、画像/描画/clipboard/IME、実PTY/handoff/ConPTY/server/TUI/desktopへの接続。
- 原典/稼働server/pane/stateの変更、正式性能達成や全OS検証を完了とすること。

## 機能要件
- F1: queryの応答有無・内容・順序・設定依存・grouped paramsを原典に合わせ、同一入力へnativeと互換の二重応答をしない。
- F2: title/progress/cwdの有効入力、sanitize/上限、無効入力で以前の値を維持する条件、RIS等resetを原典に合わせる。
- F3: 応答所有とイベント変更を公開APIで区別し、未取得応答をcheckpointで維持、再生済み応答を重複送信しない。
- F4: 一括/分割、Unicode6/11、resize/通常代替、checkpointの部分parserとmetadata/応答設定を宣言範囲で再現する。
- F5: 前workの属性/mode/文字幅/入力・操作・cell・owned projection・応答予算を後退させない。新しい可変長状態にも入力/出力の上限と失敗規則を設ける。

## 非機能要件 / 制約
- N1: 原典HEAD176b20258b2082fa92b70abebc07e08e3023caef。一次資料照合はrootだけで実施、独立agentは内部差分と契約を点検する。
- N2: full/autonomous、上流doccheck/重要taskcheck/cross/最終別context review・修正再review。taskごとlocal commit、途中push禁止・履歴維持。remote未設定。
- N3: kernel/parser/state/保存復元/公開APIにはtaskcheck、fixture/docsだけはcross/final。回帰修正はfix-only負対照/再ビルド/runtime failure/exact bytes復旧。
- N4: 各予算は論理値でありRSS保証ではない。機能廃止・互換条件緩和・破壊的移行が必要なら利用者判断へ戻す。
- N5: 新規独自実装が数十fileを超える見込みならdesign/tasksでslice分割。未成立をknown-differencesへ追加して合格にしない。

## 完了条件 (受け入れ基準)
- [ ] AC1: 原典query/metadata/設定/通知/応答所有の契約がcommit/file/bundle hashつき固定fixtureで再現され、rootが全byte再採取一致を確認する。
- [ ] AC2: 既存92case×2profileのquery5case応答残差を解消し、追加の応答有無/順序/設定依存の比較を実Rust state層が通過する。
- [ ] AC3: 一括/分割/部分parser/checkpoint/resize/resetの応答と状態を検証し、復元時の重複応答が無く、設定・未取得応答が再現される。
- [ ] AC4: title/progress/cwdが関連固定入力（既存path34caseを含む）に一致し、sanitize/invalid/resetと設定変更通知を型つきAPIから観測できる。
- [ ] AC5: default native behaviorと所有source/hash/patch/licenseを保持し、新旧の可変長状態・応答の予算と失敗規則を検証する。
- [ ] AC6: workspace checks/負対照/外部smoke/独立点検・最終reviewを通過してlocal着地し、親T3を未完了で維持して次sliceへ継続する。

## 未確定事項 / 調査
query登録順/先取り/未応答、mode2031と明暗通知、theme/pixel/cursor設定の責務、metadata sanitize/pathのOS差、callback/state保持の最小境界を一次資料と実parserで確認する。research自動発火: 複雑な既存契約・外部parser API・出力先互換が未確定。
