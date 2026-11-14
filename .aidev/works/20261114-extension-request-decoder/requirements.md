# 要件: 拡張要求の解析とbad-line制御

## 背景 / 目的
W2aのline/process/launch/flowは実装済み。次に原典parseExtRequestとLineItemの拒否/連続不正行カウンタを移し、将来controllerがJSON syntax/要求headerの検証を重複実装せず使える状態にする。

## スコープ
optionalなJSON featureの要求decoder。JSON syntaxとobject/method/id/params種別、UTF16長、duplicate property、非有限数id、未知field無視を原典に合わせる。paramsはvalidated raw JSONとして借用し、この段階で任意payloadのJS objectへmaterialize/正規化しない。
line codecのtoo_long/bad_utf8/parse error、valid reset、handler failure、20連続不正で停止要求の状態を追加する。
対象外: methodごとのschema/routing/承認/scope/起動登録、任意paramsのJS stringify互換正規化、controller pumpやrestart、実環境変更。

## 完了条件 (受け入れ基準)
- [x] AC1: 原典parseExtRequestを実行したhash/出所付きoracleと、成功/エラーcode/message、method/idのUTF16意味と長さ/finite数を比較する。null/array/type/境界/duplicate/unknown/Unicode/孤立surrogate/overflow番号を含む。
- [x] AC2: JSONの深い構造を再帰stack overflowや全tree複製なしに検証し、params原文を保持する。原典が許す未知キーの孤立surrogate/params内overflowをbad_lineへ変えない。payloadのraw借用とJS正規化未実施の責任を明記する。
- [x] AC3: LineItem→Request/Errorの流れと20連続bad-line停止要求、valid reset/handler failureの原典順序を検証する。stopはstickyとし有効行で復活しない。
- [x] AC4: Node/nativeの実process出力をline→requestへ渡すsmoke、fmt/clippy/tests/build/隔離smoke、独立taskcheck/cross/reviewを通す。task別local commit、途中pushなし、次workへ継続する。

## 制約 / 調査
既定featureにTokio/JSON hostingを強制追加しない。既存serde_json1.0.154のRawValueでsyntaxを検証し、独自JSON文法parserを書かない。
原本repo/live/stateは不変更。syntaxとheaderの確認でhost全体や全methodの移植完了としない。real entity IDは作らず、request idは元仕様のstring/numberを維持する。
researchでRawValueのmap-key/iterative skipと原典UTF16/JSON.parseの差、カウンタのreset順序を実証する。GUI無し。
