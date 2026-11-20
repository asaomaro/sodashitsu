# 点検 — 担当エンジンのMCP登録

## T1のタスク点検

独立点検は指摘0件。両エンジンが読み取る単一オブジェクトの入力定義にし、操作ごとの既存の型検証、権限と結果を維持した。MCPのRust9件が通過した。製品のdebug CLIをCodex 0.166.0とClaude Code 2.1.319から起動し、隔離したCodexの一覧とClaudeのループバックAPI要求の両方で remote_work を観測した。Claudeの試験用APIは定義を記録した後、意図したHTTP 400を返して処理を終了する。

### T1の負の対照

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

## T2のタスク点検

独立点検は指摘0件。Rust14件が、CodexとClaudeの引数、変数名、引用、固有名、末尾の単一指示、不正パスと通常起動を確認した。

## T3のタスク点検

初回の点検では、すでに動作中の通常ペインだけを照会していた。各不備の後で新規通常ペインをHTTPから作成し、別IDの稼働状態を確認する修正後、独立再点検は指摘0件。同梱CLIの不在・リンク・実行権限不足はBに engine_unavailable を確定し、PATHと作業ディレクトリの同名CLIを選ばない。公開前の認可や既存の起動を含む狙ったサーバーテストは16件、修正後の単独再テストは1件が通過した。
