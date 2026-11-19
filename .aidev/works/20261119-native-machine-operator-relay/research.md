# 調査 — 別マシンの拡張起動依頼を運ぶ既存処理

## 元の機能

- Node版 `docs/plugin-agents.md` の「起動先を選ぶ」のとおり、操作元Aが利用者の確認で担当を起動するため、接続先Bに担当CLIやそのログインは必要ない。Bにプラグイン、制作ツール、PJ、スキルを置く。
- Node版 `packages/server/src/work/WorkAgentRequests.ts` の `claim` と `validate` は依頼の現在性と一件性を照合する。`finish` と `prompt` は起動後の追加処理。有効な依頼がない場合はBへの自動切替を行わない。
- Node版 `packages/server/src/work/WorkAgentLauncher.ts` の `launch` はAの非公開状態領域に作業先を用意し、BのPJパスをAのcwdとして使わない。Bの作業操作は固定したスコープと引受に結び付く。後続のRustの起動処理もA側とB側をこのように扱う。

## 現在のRust実装

- `crates/server/src/runtime/machines/scope.rs::Pin` はmachine、peer、generation、物理connection、realm、同じログインを照合する。 `machines/proxy.rs::Relay` は枠、期限、送信フェンスとsend markerを使い、送信前と結果不明を分ける。
- `crates/server/src/runtime/http/machines/relay.rs::destination` は公開HTTP中継で、`bridge/dispatch.rs::path_allowed` の通常HTTPに許可されたパスだけを通す。 `bridge/link.rs` は固定したスコープに対応するactorを得てから専用のmux streamを受け付ける。
- `crates/server/src/runtime/bridge/realm.rs::Realms::actor` は現在の物理linkとrealmを確認する。detachで古いActorを閉じ、resumeは同じログイン相当の秘密を再利用するが別Actorを生成する。引受では物理Actorを所有者として識別する必要がある。 `bridge/link.rs::run` は物理 `Lifetime` を閉じた後にドライバーを回収し、その後に `Realms::detach` を呼ぶ。既存の `Actor::current` だけでは回収中に物理資格が既に失効したことを検出できない。
- `crates/server/src/runtime/tasks/operator.rs` は現在の拡張の資格、アプリ、ワークスペースの版、物理PJ、最初の指示を保持する。通常HTTPの `runtime/http/work/extension_operator.rs` はbridge由来の呼出を受け付けない。
- `crates/server/src/runtime/operator_requests/launch.rs` はローカルの同じ現行WebSocketからの明示承認、固定エンジン、物理実cwd、実PTYを扱う。入力はローカルの設定済みプロジェクト用なので、遠隔のBを対象とするAの起動には別の取り付け・所有の照合が要る。

- `crates/tasks/src/machine_operator.rs` の厳密な一覧・引受・照合と `crates/machines/src/control.rs` の専用種別を使える。能力の広告は現行まで保留され、公開中継の許可表にも専用パスはない。

## 設計へ渡す判断

- 受け渡しは専用ChannelKindと固定パスを使う。Aの通常一覧はScopeにピン留めされたデータだけを返し、承認時にのみ定型の内部操作を使う。BにはAのブラウザーCookieや任意ヘッダーを転送しない。
- Aが送り始めたときに限り、失敗は結果不明となり得る。Bのclaimは一回だけ、接続の再生成や依頼失効で使えなくなる。公開一覧には本文や引受値を載せない。Bの拡張には依頼状態だけを返す。
- 指示は最大64KiBのUTF-8。内部レスポンスの包絡を含む最大長を定義する。公開一覧のサイズは現行値と同等に保つ。
- 確認はLinuxのOpenSSHによる接続の既存資料と実Fixtureを使う。A上でのPTY起動とBの作業を実行する道具は後続で結線する。
