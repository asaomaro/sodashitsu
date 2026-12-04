# レビュー記録

## タスク点検ログ

- [must][conv:-] T1 R1 `crates/apps/src/project_reply.rs:126`: 未知error codeのconfig journalを受け入れ、CLIで確定拒否と扱える。既知config errorを有限化し、未知応答をID付きunknownとする。修正済み（R2再点検0）。
- [must][conv:-] T1 R1 `crates/sodactl/src/workspace.rs:184`: 401/403の本文を検証せずnot_sent/auth拒否とし、送出後にもそのphaseを保持する。既知status/codeの厳密照合と送出後unknownを分ける。修正済み（R2再点検0）。

T1 R2: 修正差分と実TCP fixtureを別contextで再点検し、指摘0。検証の実行はrootが引き続き担当する。

T2 R1: 指定CLI3filesのread-only独立taskcheckは指摘0。T3の専有編集と並行して読取り点検のみ実施。fmt/build/単体/実CLI/負対照は全作者STOP後に未実施であり、T2未チェックを維持する。

T3 R1: 全対象差分を別contextで静的点検し指摘0。rootのrelease TUI385件PASS後も、通常配布pairの実TTYは未検証として受入を保留する。

## Rootの実経路発見（T3）

- [must][conv:-] `local_workspace.rs` のadoption_triedがoverlay全体で残り、2回目のPJ clear後に画面が採用されない。対応: operation ID+記録generationで試行/future/completionを束縛、限定回帰追加。T3 R2独立再点検0、実TTY再検証待ち。
- [should][conv:-] `ui.rs::heading` は空名workspaceで対象IDを表示しない。対応: shortIDを先頭にcanonical IDと名前を併記。空名回帰追加、R2再点検0、実TTY再検証待ち。

- [must][conv:-] Root実TTY v3でPJ解除後Escが旧一覧へ戻ることを発見。`ui.rs::invalidate`で旧rowsとproject/viewer/records/confirm戻り先を同時退役する最小修正。v4限定回帰・実負対照・同正例再通過と実TTY project-v4が通過。T3 R2後の差分としてcross/fresh finalへ引継ぐ。

T3のR1/R2は各指摘0。adoption/header/navの実TTY再検証はv4で通過。T2の実行保留記述は履歴であり、T2はf2bba2a2で検証済み。

- [must][conv:-] Root T4 run交代で`files::verify_read_run`がrun不一致をUnknownへ潰し、完了後に旧一覧を退役しない。設計113–115に従い型付き失効とUI/draft/候補の退役へ修正する。T3上限2回後なのでcross/fresh finalへ引継ぐ。

T3 run失効修正: 391 unit PASS、Ok(false)のみを戻す負対照FAIL101と同保存正例PASS、通常buildv5と実run退役/明示選択/新ACK/新PID入力/TTY復元が通過。自己PJの希望generation維持と後続ABA退役も限定回帰とpublic v2で確認。cross/fresh finalに修正差分を引継ぐ。

## Cross R1（全タスク後）

CHECK: ok
FINDINGS: 0

独立Terra mediumの新contextで、通常CLI/sharedDTO/TUI owner・記録/採用・入力・T4証拠の横断不変条件を点検。実行/編集なし、rootがreport cross0を記録。直近run失効修正を含む。

## 独立最終レビュー R1（新context）

CHECK: ok
FINDINGS: 0

新しいTerra medium contextがbasef684ddc6から全差分・未コミットの証拠/最終matrixを点検。要件/価値/正確性/保守性/AGENTSと条項、D6/D9/D19、通常CLIの認証/ID/journal、TUI所有/入力/原文表示/復帰を照合し、対応を要する指摘なし。外部一次資料はrootが担当し、reviewerは実行/編集なし。crossとは別context。

rootも12AC/価値と実配布経路の照合を完了。全受入は今回のLinux通常機能に限定し、会話binding・他OS・SSH新機能等を含めない。walkthroughは責務と状態の寿命が複数moduleをまたぐため作成した。
