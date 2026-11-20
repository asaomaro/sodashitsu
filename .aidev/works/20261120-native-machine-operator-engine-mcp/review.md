# 点検 — 担当エンジンのMCP登録

## タスク点検ログ

### T1のタスク点検

独立点検は指摘0件。両エンジンが読み取る単一オブジェクトの入力定義にし、操作ごとの既存の型検証、権限と結果を維持した。MCPのRust9件が通過した。製品のdebug CLIをCodex 0.166.0とClaude Code 2.1.319から起動し、隔離したCodexの一覧とClaudeのループバックAPI要求の両方で remote_work を観測した。Claudeの試験用APIは定義を記録した後、意図したHTTP 400を返して処理を終了する。

#### T1の負の対照

以前の最上位 oneOf の定義に一時的に戻して同じ新規テストを実行すると失敗した。復元した2ファイルが退避前と一致することを cmp で確認した。

```text
running 1 test

thread 'work_mcp::tests::tools_list_exposes_one_object_usable_by_both_engines' (1922979) panicked at crates/sodactl/src/work_mcp/tests.rs:83:5:
assertion failed: !["oneOf", "anyOf", "allOf"].iter().any(|key| schema.get(key).is_some())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test work_mcp::tests::tools_list_exposes_one_object_usable_by_both_engines ... FAILED

failures:

failures:
    work_mcp::tests::tools_list_exposes_one_object_usable_by_both_engines

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 39 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

### T2のタスク点検

独立点検は指摘0件。Rust14件が、CodexとClaudeの引数、変数名、引用、固有名、末尾の単一指示、不正パスと通常起動を確認した。

### T3のタスク点検

初回の点検では、すでに動作中の通常ペインだけを照会していた。各不備の後で新規通常ペインをHTTPから作成し、別IDの稼働状態を確認する修正後、独立再点検は指摘0件。同梱CLIの不在・リンク・実行権限不足はBに engine_unavailable を確定し、PATHと作業ディレクトリの同名CLIを選ばない。公開前の認可や既存の起動を含む狙ったサーバーテストは16件、修正後の単独再テストは1件が通過した。

#### T3の負の対照

同梱CLIのファイル検証を一時的に除くと、同梱CLIのない担当を起動済みと報告して試験が失敗した。復元を cmp で照合し、元のコードでは同じ試験が通過した。

```text
running 1 test

thread 'runtime::machines::scope::tests::machine_launch::machine_launch_refuses_unusable_companion_with_path_and_cwd_decoys' (1952258) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:744:9:
assertion `left == right` failed: missing: {"location":{"pane_id":"2c075480-4108-4c0b-967b-51a08fa94364","run_id":"bb995d4a-e2ff-4c47-b690-066ceea56c3f","tab_id":"c94c2f8c-a8f4-4758-9f9e-c3d586025db1","workspace_id":"9c4be843-4f70-46eb-98a0-1f704ec56ea4"},"operation_id":"c7ba42e7-5455-420f-9609-559974280c39","request_id":"ec2d1139-cb69-4831-883c-72ba7f73c956","state":"launched"}
  left: Null
 right: "engine_unavailable"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::machine_launch::machine_launch_refuses_unusable_companion_with_path_and_cwd_decoys ... FAILED

failures:

failures:
    runtime::machines::scope::tests::machine_launch::machine_launch_refuses_unusable_companion_with_path_and_cwd_decoys

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 842 filtered out; finished in 0.16s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T4の予備検証

両SDKと両エンジンの4組の実PTYで、AとBの同名ファイルを区別し、B上のコマンドによる副作用一回と、SSH切断後の同じPTYからの型付き拒否を確認した。同じPIDとプロセスの開始時刻を照合した。引用符・空白・バックスラッシュ・日本語を含む配布場所のTOMLとJSONを実際に解析した。実CodexのApp Serverと、Claudeの隔離したループバック要求に、生成した名前で remote_work が載った。

## 横断点検

AのプロジェクトルートとMCP子の実作業ディレクトリそれぞれに、Bとは異なる同名ファイルを配置した。既存のCodexとClaudeの設定に旧来の固定名の偽サーバーを置き、現在の固有名でMCPを発見でき、既存設定が保たれることを確認した。配布用の --require-engines を必須とした。環境変数なしでは先に失敗し、両方の実エンジンを指定した予備試験は4組すべて通過した。独立再点検は指摘0件。

## 最終独立レビュー R1

- [must] 別のMCPサーバーも remote_work を公開する場合、現在の案内文ではBに固定された今回の登録を区別できない。設定と案内文で同じ生成名を使用し、実CodexとClaudeの両方で同名ツールの併存を確認する。

初期指示とエンジン設定が同じ生成済みの登録名を参照するようにした。前の案内に一時的に戻すと登録名の一致試験が失敗した。退避した実装との差分がないことを cmp で確認し、復元後のRust14件が通過した。

```text
running 1 test

thread 'file::linux::tests::remote_work_registration_keeps_engine_configuration_and_instruction_separate' (2051166) panicked at crates/tasks/src/file/linux/tests.rs:135:9:
assertion failed: guide.contains(&format!("remote_work from MCP server {name}"))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test file::linux::tests::remote_work_registration_keeps_engine_configuration_and_instruction_separate ... FAILED

failures:

failures:
    file::linux::tests::remote_work_registration_keeps_engine_configuration_and_instruction_separate

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 75 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tasks --lib`
```

## 最終独立レビュー R2

初期指示と設定の登録名が一致し、同名の別サーバーを併存させた両実エンジンで検証した。外部releaseのログと証跡のSHA-256が一致した。前回の指摘は解消し、必須・推奨・任意の残指摘は0件。
