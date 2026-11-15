# 仕様: 新規利用向けSodashitsu

## 方針 / 依拠
requirementsの最新指示とresearchのruntime監査に従う。旧Node形式・quirksの再現を本体から削除し、現行native schema/API/manifestを一つだけ定義する。既定値は現行configで明示的に任意の項目だけに設け、旧docの救済には使わない。変換が必要なら独立tool、現在は本体へ追加しない。

## 構成と単一所有
Rust serverがdomain/PTY/端末/承認/予約等の正本。CLI/TUI、Vue、native desktopは現行versionのAPIへ接続する。保存はtyped serde、entityはUUID、時刻はUnix epoch ms。protocol/保存/manifestはcurrent versionだけを受理し、unknown version/不正形を拒否する。旧名alias/旧format分岐/自動convertを持たない。

通常の再起動はRust自身が書いた現行stateから復元する。process/入力/失効/保存の意図と終了所有を保持し、初回Node handle/state/cookie/approvalの引継ぎはしない。日常のRust更新も単一所有/整合保存を前提にし、Node版向けbridgeを持たない。

## 最初の実装: 互換処理除去
1. native-state-auth: SessionFile validatorとAuthServiceのNode-specific処理/比較fixtureを撤去。native domainはUUID/typed layout/明示schema、authは生成256bit bearer secretとSHA-256 verifierのみ、数値時刻、strict current record。scrypt/chrono/hex-prefix/JS Cookie挙動を削除する。認証actorのaccepted intent/失効lease/Receiver fenceは通常安全機能として保持する。
2. native-extension-json: raw UTF16/ECMAScript serializer/locale timestamps/旧登録shell adapterを削除。standard UTF8/serde JSON、有界parser/queue、現行NDJSON envelopeとJS/native discriminated entry、数値承認時刻にする。任意shellが必要なら明示executable+argvという通常entryで指定する。
3. native-terminal: published alacritty/vteの通常coreへ戻し、compact16byte Cellを維持。xterm width profile/compatibility flags/query文字列模倣/旧aliasを削除し、native byte feed/状態/応答・metadataを検証する。
4. 各段階で旧oracle/旧smoke/互換docsの参照を外す。全解除後tools/compatを削除し、性能collectorと必須license/履歴を保持する。APIを旧仕様へつなぐためだけの一時shimは作らない。

## アプリとしての結線順
cleanup後、native domain/persist/authを実serverへ結線し、soda起動/新規state/ログイン/HTTP/WS/状態読取りまでを動かす。次にlive PTY/端末/所有と再接続、Vue接続を実装し、起動して操作できる成果物を先に成立させる。以後、拡張host/配布・workspace/Git/agent hooks/graph/usage/schedules/remote等の各機能、CLI/TUI、desktop/mediaを独立workで追加する。旧機能一覧は機能の取りこぼし検査に使い、旧メッセージとのbyte一致は要求しない。

## 認証 / 保存 / 拡張のnative契約
- bearer token/session secretはgetrandom32bytes、canonical base64url43文字。保存はSHA-256 verifierだけ、subtleによる定時間比較。password認証は導入しない。Cookieはこのcanonical secretだけを扱い、JS URI decode/Unicode trimを再現しない。HttpOnly/SameSite/Secureを適用し、LANはTLSとOrigin/Host検査を必須にする。
- auth/domain/configは現行schema version必須、typed fields/UUID/数値時刻。UTF8不正・旧fields・旧timestamp・旧IDを拒否する。未知formatで空stateへ作り直さずエラーとし、新規のmissing stateだけを初期化する。
- extension manifestは一つのcurrent schemaでentry種別Node/nativeを定義。起動は絶対program/argv、Node resolver独立、承認/scope/整合性/失効・子孫停止は維持する。NDJSON request/reply/eventはtyped envelopeで、旧id型/旧名aliasを受理しない。
- JSONのサイズ/深さ/ノード、frame/端末cell/queue/並列数を明示制限し、悪意ある深い入力を受理するための特殊parserを持たない。

## UI / OS / 性能
Vueはcurrent APIへ直接更新して使い、backendへ旧client adapterを置かない。複雑な端末WebViewは必要時、立ち絵/会話/通知/設定はnative toolkit（Slint候補）を採用する。録音/画面取得/OS読み上げ/clipboard/IME/画像など通常機能を確認する。音声合成Pythonは通常のservice境界で呼ぶ。

Linux/WSL/Windows/macOSは実装/実機結果を分け、未検証を合格扱いしない。性能の比較条件・基準B・合格閾値はrequirements AC14/fixtures/perf/conditions.jsonを保持する。採取と比較は実装完了段階で隔離state/portだけを使い、実利用environmentは変更しない。

## 検証とAC対応
- AC1: Rust artifacts/残るruntime表、server/CLI/TUI/desktopの実起動。
- AC2: 互換処理inventoryの全項目除去、native正負schema/UUID/save/restore、旧doc拒否。
- AC3: current Vue/HTTP/WS/認証/イベント/入力の結合とE2E。
- AC4: current CLI/TUI commands、JSON/終了コード、利用手順。
- AC5: native VT/Unicode/画像/byte feed/resize/snapshot/応答、PTY実結合。
- AC6: explicit Node/native entryの実process、resolver/承認/停止。
- AC7: current manifest/安全なarchive/targets/pack-install-enable-remove。
- AC8: auth/revocation/Origin/権限/scope/拒否の実検証。
- AC9: native NDJSON/queue/rate/EOF/子孫/FDの試験。
- AC10: native window interactionsとOS付随機能の実機検証。
- AC11: current Vue/WebView/IME/clipboard/フォーム/終了・分離。
- AC12: Python音声とnative mediaの結合/停止。
- AC13: OS機能別の実機台帳。
- AC14: 固定した正式benchmarks/全trial/失敗とCPU/PSS/latency結果。
- AC15: native停止/再起動/更新/障害復旧、同時所有禁止。
- AC16: 各work/taskのaidev記録/local commit/最終review/外部smoke。
- AC17: 新規導入/current config/API/依存/OS docs、runtime converter不在。

## 分割
複数領域にまたがるためarchitectureを実施する。本workは全製品の親として統合test/reviewを受け持ち、cleanup3領域と各製品機能を独立workで進める。旧workを完了へ書き換えず、最新指示で廃止した事実と再利用するコードを追跡する。
