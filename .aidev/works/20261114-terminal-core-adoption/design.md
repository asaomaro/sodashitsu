# 仕様: 有限入力のRust端末状態コア

## 概要 / 設計方針
本workは既存端末を置換する前の、実行可能な低層state adapterを作る。alacritty_terminal 0.26.0（Apache-2.0、MSRV1.85、default features無効）を所有コピーで固定する。原典との47case比較、vt100 0.18.1との対比、3つのopt-in hook試験が根拠。vt100はIRM/DECAWM/属性等の追加差があり、今回は採用しない。研究用prototypeを製品へそのまま接続せず、版・差分・APIを検査してから取り込む。

端末状態の基本操作と、bounded replay checkpointを先に提供する。**無期限live Mirror、原典のANSI snapshot/history serializer、metadata/query互換、reverse-wrap/blink/overline、TUI画像・描画、PTYは完成しない**。既存機能の廃止ではなく、製品結線前の内部層の段階受入である。親T3は未完了を維持し、次のterminal compatibility workで連続sessionと不足分を進める。候補native応答をPTYへ転送してはならない。

## 対象範囲
- third_party/alacritty_terminal/: upstream srcの23Rustfile、license/manifest/README、独自差分台帳。Termにwidth callback、inactive readonly getter、non-reflow resizeの3hookのみ。既存resize/default widthの動作は維持。PTY APIを呼ばない。
- crates/terminal/{Cargo.toml,src/lib.rs,src/widths.rs,tests/compat.rs,examples/terminal_smoke.rs}。
- tools/compat/terminal/に固定fixture/width table/期待差一覧と採取ツール、dependency/provenance記録。研究probeは.aidev内に保持。
- Cargo.toml/lock、scripts/smoke、.aidev/config.yml、docs/terminal-core.md、親進捗。

## 依拠する既存の事実
- research F2/F3/A1: frozen Mirror.tsのwrite/flush/serialize/plainText/historyAnsi/query/metadata。F4/A2: TUI Unicode11/画像/応答非転送。rootが原本を直読済み。
- research F5/F15/F21: 寸法1..4096/area1M、headless effective cols>=2、server scrollback既定5000/上限10000。
- research F7/F12/F13/F20およびkernel-probe.patch: upstream Term/grid/Cell/resizeのAPI、std parser OSC/結合文字は自然に有限ではない。candidate依存/lock/licenseはresearch-sources.json。
- evidence/kernel-probe.json: 38/47はactive projectionのみ。nullとspaceはこのprojectionで正規化。全状態/ANSI適合率ではない。
- 新規Rust端末層は存在しない（requirements時点のcrates/一覧）。既存codecはprotocol crateにあるが本workでは変更しない。

## インターフェース / データ構造
`sodashitsu-terminal`の`Session::new(Config) -> Result<Session, Error>`。Configはcols/rows/scrollback、WidthProfile::Mirror6|Replica11、Limitsを所有し、default 132×43/history5000、width Mirror6。

Limits: input_bytes既定4MiB/最大64MiB、operations既定65536/最大1M、allocated_cells既定2M/最大48M。全て非零で最大以内。dimsはrequested cols1..4096/rows1..4096、effective cols=max(2,cols)、effective visible area<=1M。history<=10000。allocated cellsの事前上界は`effective_cols*(2*rows+history)`。resize前にもchecked計算で検査する。上限超過は無変更エラー。既定が極端なdimensions/historyを拒否することを明記し、live製品の設定変更として黙って持ち込まない。

`write(&str)`はUTF8文字列の全byte数を残予算と比較し、空writeはno-op。受理後は同期処理で反映する。1回のsizeでなく**session累計**予算であり、OSC/結合文字/解析bufferの総増加を有限にする。`resize(cols,rows)`も先にdimension/cell/operation予算を検査する。同size resizeはno-op。検査成功した非空write/実resizeをOperationとして保存する。UTF8 byte分割decoderは持たず、元Mirror同様文字列入力。制御列/Unicode境界を跨ぐ複数writeに対応。

`view() -> View<'_>`はtermを借用するreadonly境界。normal/alternateの両grid、active/cursor/input modesの型つき観測を提供する。`View::projection() -> Result<Projection, Error>`はtest/diagnostic用の所有値で、visible glyph/width、attrs（nativeの持つもの）、link、cursor、dimensions、bracketedPaste/applicationCursorKeys/alternateを出力。空/明示spaceの区別はこのprojectionで消える。view生gridは外へ公開せず、cell/lineをiteratorで取得し、所有projectionを作る前に呼出側が大きさを認識できる。

`checkpoint() -> Result<Checkpoint, Error>`はConfigと受理Operation列を共有し、未取得native応答の有限copyを持つ不変の内部形式。COW等で以前checkpointが後続writeに変更されない。`Session::restore(&Checkpoint)`はnewして全operationsを再実行する実処理。restoreでは各operationの処理後に再生応答を排出し、全再生後にcheckpointが保存した未取得応答だけを戻す。外へ再送しない。元sessionで応答を随時取り出していた場合にも再生の応答累積で失敗させない。wire形式/永続形式/ANSI snapshotではない。Nodeを実行しない。比較は状態観測とnormal/alternate/scrollbackの全cell・wrap・cursorを含め、native状態の再現性を確認する。reset()は新しいbackend/parserに作り直し、operations/予算/native event errorを空にし、初期dimensions（Configのcols/rows）へ戻す。

`take_native_responses()`は候補差分検証専用。上限64KiB/1024件でPtyWriteだけ採取し、他event（clipboard/GUI/PTY等）を実行しない。溢れたsessionはPoisonedになりwrite/resize/checkpointを拒否、resetで回復する。原典互換応答という名称/featureを付けず、server/replica response ownershipは次workの責務とする。今回input budgetとresponse cap以外の処理panicをcatchして継続するAPIは作らない。

Capability列挙/文書は「native buffer、original width6/11、non-reflow resize、bounded checkpoint」を実装済みとし、wire serializer/query/metadata/unsupported modes/images/PTY/live sessionを未成立として明示する。backend missing attributesを互換済みfalseとして売り込まない。projectionのblink/overline未保持はraw diffで残す。

## 振る舞い / 状態遷移
```mermaid
stateDiagram-v2
  [*] --> Ready: valid Config
  Ready --> Ready: accepted write / resize
  Ready --> Ready: admission error (state unchanged)
  Ready --> Poisoned: native response overflow
  Ready --> Ready: checkpoint / restore into another Session
  Poisoned --> Ready: reset
  Ready --> Ready: reset
```
入力上限に達しても既存viewとcheckpointは観測できるが、予算を超える追加入力は拒否する。これは有限の解析・採用試験sessionであり、長時間稼働paneへ直接結線してはならない。将来continuous coreではこの制約を置換してからlive接続する。

原典width profileはfrozen headlessの全codepoint採取run（6:309、11:888）から生成、binary searchで引く。Rust charのscalarのみを処理しcontrolはNone。Unicode table更新は固定oracleの再採取とレビューを要する。原典幅1が内部2へ正規化されるケースとwide cellが安全に扱えることを確かめる。

## 比較 / エラー処理
原典47caseのprojectionを実adapterから生成し、dimension/cursor/cells/inputModes/alternate/attrs/links/native responsesの差を判定する。期待差をcase+fieldで固定し、差が増減しても失敗させる。9caseの残差は機能互換合格と扱わない。Replica11についても同じinputのwidth-only oracleとgeometryを比較し、個別差を明記する。

全caseをwrite一括とchar境界分割で比較する。checkpoint復元は本adapter同士の全観測stateを比較し、原典ANSI serializerを再現したと称さない。admissionエラーは寸法/limits/overflow/操作数/累計bytesを区別し、全てbackend/state/operation列を変えない。response overflowは処理途中なので部分反映+Poisonedを明示。allocationのOOM復帰を保証せず、cell/byte上界はRSS上限や削減率ではない。

## ドメイン固有 / 検証
Entityを生成しないためUUIDは不要。原典/live/sourceへ書かず、比較Nodeは開発時のみ。license保持/差分再生成、cargo全checks、meaningful budget/resize/checkpoint/split/native-response tests、negative control、独立taskcheck/cross/finalreview、外worktree既存12smoke+terminal smokeを実施。Windows/macOSのAPI存在と実機検証は区別する。

## 受け入れ基準との対応
- AC1: capture-terminal/capture-widthsのfrozen sourceから47case/34path/2width profileを固定し、全byte再生成記録を保存する。
- AC2: 実Sessionへfixtureのwrite/resizeを投入しview/checkpoint/restore/reset/native応答境界を実行する。原典wire snapshotは未成立とする。
- AC3: 原典expected state/応答からcase+field差分を固定し、採用projectionの38caseと既知9caseの差を判定。full ANSI/metadata/images等は後続台帳に残す。
- AC4: research-sources/prototype diff/license/Cargo.lockを入力に採用記録と資源/OS matrixを作り、親T3を未完了で維持する。
- AC5: Cargo checks、全case比較、finite session異常系、別worktree release smokeを入力とする検証結果を保存する。
- AC6: 各文書/重要task/差分全体の独立点検をCLI記録し、タスクlocal commitと親進捗/次workの明示を残す。

実装時補足D3: owned projectionはcell metadata + copied text/linkの論理payloadを事前に数え8MiB超をObservationBudgetで拒否する。共有URIがcell数倍に複製される増幅を防ぐ。借用観測/既存stateは変えない。allocator/RSSの厳密上限ではない。
