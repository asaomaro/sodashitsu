# 仕様: 通常CLIから稼働中の拡張を管理する

## 概要と設計方針

`sodactl ext` を通常の管理接続に結線する。既存の実行・承認・保存の責任はサーバーが持つ。CLIは対象の解決、応答の採用、再送しない変更要求、利用者への結果表示を担当する。実装はCLI内の専用モジュールとヘルプに収める。正式smoke、利用手順、検証方針の更新を同じworkで扱う。[要件](requirements.md)

## 依拠する既存の事実

- 元の操作名と完全key優先の解決順は固定TS `packages/cli/src/commands/ext.ts`。旧版とのunsupported互換は受け継がない（P1）。
- 現行ルートとkey検査は `crates/server/src/runtime/http.rs`、応答の形と変更受付後の結果喪失は `crates/server/src/runtime/extensions.rs`（P2–P3、P6）。
- 通常認証・URL/CA・タイムアウト・再送なしのHTTPは `crates/sodactl/src/{client,machines}.rs::{option_pairs,Server::connect,Server::request,response_bytes}` を使う。呼出し時に同じ接続先の `Origin` を付ける（P4）。
- `crates/extension-host/src/logs.rs` は未完行を含め最大201行、各4096バイト。受入済みのサーバー実行ファイルと拡張の試験fixtureを再利用できる（P5、P7）。[一次照合](primary-notes.md)

## インターフェースとデータ

各コマンドの末尾は `--url URL [--ca-file ABS]` とし、通常の `SODA_SESSION` を使う。

| コマンド | HTTP要求 | 採用する結果 |
| --- | --- | --- |
| `sodactl ext list --url URL [--ca-file ABS]` | `GET /api/v1/extensions`、空本文 | 一覧のobject |
| `sodactl ext log REF --url URL [--ca-file ABS]` | 一覧取得後に `POST /api/v1/extensions/log`、JSON `{"key": "…"}` | 一致する `key`、`lines`、`dropped` |
| `sodactl ext reload --url URL [--ca-file ABS]` | `POST /api/v1/extensions/reload`、空本文 | `{"completed":true}` |
| `sodactl ext restart REF --url URL [--ca-file ABS]` | 一覧取得後に `POST /api/v1/extensions/restart`、JSON `{"key": "…"}` | `{"completed":true}` |

`log` と `restart` は一覧を一度取得し、REFと完全一致するkeyを先に探す。なければREFと完全一致するidが一意の場合だけ採用する。欠落・曖昧は対象操作を送らず終了する。`reload` は対象を取らないので直接一度だけ送る。サーバーの `completed: true` を確認した時点を完了とし、拡張の新しいrunが起動したという保証は付けない。

応答は本文4 MiB、JSONノード65,536個を上限とし、成功応答は単一JSONとして厳密に読む。一覧は `ready`、`problem`、`extensions`、`problems` の型と、選択に使う行の `key` と `id` を検証する。`key` は空でないASCII・制御文字なし・640バイト以下、`id` は現行登録の `registration::identifier`（小文字英数字で始まる英数字・`_`・`-`の1〜64 ASCII bytes）を利用する。使用するJSONフィールドの重複と一覧内のkey重複を拒否する。同じidを持つ行は保持し、REF解決時に曖昧さを判定する。`ready: false` も一覧結果として表示し、対象操作は検証済みの一覧で解決できた場合だけ送る。他の管理情報は有界のJSON値として返す。ログの要求keyとの完全一致、文字列の `lines`（最大201行・各4096バイト）と `dropped`（`u64`）を確認する。変更応答は真の `completed` を要求する。

## 結果表示とエラー処理

成功は stdout に `{"phase":"observed","result":…}` のJSONを一行出し、終了0。C1・DEL・Bidiを含む制御文字をエスケープし、最悪6倍のエスケープと包装を見込んで改行込み `6 × (4 MiB + 256)` バイト以内に一行を組み立ててから書く。失敗は stderr に有限の `phase` と `code` の一行JSONを出す。生のサーバー本文や資格情報を転記しない。出力に失敗した場合はexit 1とし、配管が書込み中に切れた場合はstdoutに一部のバイトが残り得る。完了を確認済みのPOSTも再送せず、出力失敗をサーバーの結果不明として扱わない。

| 状況 | `phase` | `code` | 終了 |
| --- | --- | --- | --- |
| CLI引数・接続設定・資格入力が不正 | `not_sent` | `invalid_arguments` または `invalid_connection` | 2 |
| 一覧で対象が欠落・曖昧。対象操作は未送信 | `not_sent` | `target_not_found` または `target_ambiguous` | 2 |
| 認証や要求がHTTPで明示的に拒否された | `rejected` | `auth_rejected` または `http_rejected` | 3 |
| 一覧・ログの応答が壊れている、上限超過、切断、明示拒否以外のHTTPエラー | `unobserved` | `observation_failed` | 1 |
| 変更POST試行後、完了も明示拒否も得られない | `unobserved` | `outcome_unknown` | 1 |
| 完全な成功行を構築・出力できない | `unobserved` | `output_failed` | 1 |

HTTP 400/401/403/404/409/413/429は明示拒否とする。サーバーの `crates/server/src/runtime/http.rs::operation_error` は結果不明も503で返すため、変更POST試行後の503、502/504などの明示拒否以外、切断、不正JSON、上限超過、`completed` の欠落・偽は `outcome_unknown` とする。変更要求を再送せず、次の操作を決める前に一覧と必要なログを確認するよう手順に記す。

## 検証と独立点検

- 実CLIを隔離したHTTP fixtureに接続し、対象解決、正しい要求順と回数、出力と終了、変更後の切断・不正応答・明示拒否を少数の試験で検証する。実サーバーとの全ケース結合は、既存release targetと受入済み `soda` を使い、コミット済み別worktreeから正式smokeを一度実行する。変更した共通経路があればその範囲の回帰だけ加える。
- T1の認証・対象解決・変更結果の境界には独立taskcheckを掛ける。T2の文書・fixtureは、タスク間契約だけを対象にした一回のcrossで照合する。独立最終は別コンテキストで最終差分、全ACと試験証拠を確認する。修正時はその差分と影響範囲を再確認する。
- `AGENTS.md` に、影響範囲での検証選択、正式別worktreeでの結合の一本化、受入済み領域の再利用、回帰修正時の負対照、独立点検の役割を記す。証拠は `test-result.md` の対象HEAD、実行内容、配布物・必要入力の識別、結果と参照先にまとめる。同じ配布物の証拠を再掲しない。

## 受け入れ基準との対応

- AC1: 実CLI引数とfixture／実サーバーの一覧を入力に、一覧・ログ、完全key優先、一意id、欠落・曖昧を観測する。
- AC2: 私有の有効な拡張を入力に、reloadと解決したkeyによるrestartを実行し、要求回数と `completed: true` を確認する。
- AC3: 不正引数、認証拒否、明示拒否、過大・異常JSON、変更POST送信後に応答を失うfixtureを入力に、要求回数、stdout/stderr、phase/code、終了を確認する。成功行を出す前の応答失敗ではstdoutを空に保ち、成功行の出力失敗は区別する。
- AC4: 上記CLI契約を入力に、通常のhelpと利用手順の引数、出力、終了コード、結果不明時の一覧再確認を揃える。
- AC5: [要件](requirements.md) と本設計の検証方針を入力に、`AGENTS.md` の検証・証拠・独立点検ルールを更新する。
- AC6: コミット済み差分、隔離fixture、受入済み `soda` と今回の `sodactl` を入力に、関連試験、別worktreeの正式smoke、独立最終レビュー、strict、履歴保持の統合・pushを記録する。
