# テスト結果 — Webの同tab配置

## 実行したもの

- T1: fmt check と限定 release arrangement_plan 3 passed / 0 failed。詳細はreview.mdのT1記録。
- T2 gate R1: buildの型検査でexit2。unitは未実行。

## 失敗の証跡

T2実装中の型検査。修正前の生出力（元log/SHAはimmutable receipt参照）。

```text
PRIVATE_ENVIRONMENT /tmp/soda-web-pane-arrangement-t2-web-v1-b93bqqae
RUN ["/home/asaomaro/.cache/node/corepack/v1/pnpm/12.10.1/pnpm-native", "--dir", "web", "build"]
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
src/components/PaneArrangementDialog.vue(29,110): error TS18048: '__VLS_ctx.plan' is possibly 'undefined'.
src/components/PaneArrangementDialog.vue(29,165): error TS18048: '__VLS_ctx.plan' is possibly 'undefined'.
[ELIFECYCLE] Command failed with exit code 2.
```

## 起動確認（smoke）

未実施。

## 受け入れ基準ごとの判定

T2と正式結合の完了待ち。

## 未検証の穴

正式browser、他OS、遠隔、OS実機IME。

## T2 decoder 回帰 RED（修正前）

未知paneを含むReplace応答を拒否する試験は修正前に実1件失敗。grep対象外5件は未実行で合否集計から除外。receipt: web-pane-arrangement-t2-decoder-red-v1、exit1、0.846秒、SHA256 fbd36c48c9f5305cc5eb0d3bd2386543a289a1dbe838835ee816d589325aab34。

```text
PRIVATE_ENVIRONMENT /tmp/soda-web-pane-arrangement-t2-decoder-red-v1-m5ag8plh
RUN ["/home/asaomaro/.cache/node/corepack/v1/pnpm/12.10.1/pnpm-native", "--dir", "web", "exec", "vitest", "run", "tests/pane-arrangement.test.ts", "-t", "rejects an unknown pane introduced by replacement"]

[1m[30m[46m RUN [49m[39m[22m [36mv5.0.1 [39m[90m/workspaces/sodashiitsu-rust/web[39m

 [31m❯[39m tests/pane-arrangement.test.ts [2m([22m[2m6 tests[22m[2m | [22m[31m1 failed[39m[2m | [22m[33m5 skipped[39m[2m)[22m[32m 6[2mms[22m[39m
   [31m❯[39m pane arrangement wire [2m(6)[22m
     [2m[90m↓[39m[22m checks the screen, peer order, visibility and connection
     [2m[90m↓[39m[22m binds plans, split reservation, runs, input and applied witness
     [2m[90m↓[39m[22m requires an edge move reservation and rejects malformed digests
     [2m[90m↓[39m[22m allows newly visible surviving runs after replacement while excluding the peer
[31m     [31m×[31m rejects an unknown pane introduced by replacement[39m[32m 5[2mms[22m[39m
     [2m[90m↓[39m[22m accepts only typed envelopes and matching rejection statuses

[31m⎯⎯⎯⎯⎯⎯⎯[39m[1m[41m Failed Tests 1 [49m[22m[31m⎯⎯⎯⎯⎯⎯⎯[39m

[41m[1m FAIL [22m[49m tests/pane-arrangement.test.ts[2m > [22mpane arrangement wire[2m > [22mrejects an unknown pane introduced by replacement
[31m[1mAssertionError[22m: expected [Function] to throw an error[39m
[36m [2m❯[22m tests/pane-arrangement.test.ts:[2m44:67[22m[39m
    [90m 42|[39m   const replacementAfter={...after,screen:{...after.screen,visible_run…
    [90m 43|[39m   const p={...plan,intent:replacement,after:replacementAfter};
    [90m 44|[39m   expect(()=>prepared({op:'prepared',plan:p},before,replacement)).toTh…
    [90m   |[39m                                                                   [31m^[39m
    [90m 45|[39m  });
    [90m 46|[39m  it('accepts only typed envelopes and matching rejection statuses',()=…

[31m[2m⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯[22m[39m


[2m Test Files [22m [1m[31m1 failed[39m[22m[90m (1)[39m
[2m      Tests [22m [1m[31m1 failed[39m[22m[2m | [22m[33m5 skipped[39m[90m (6)[39m
[2m   Start at [22m 09:52:26
[2m   Duration [22m 205ms[2m (transform 79%, import 13%, tests 5%, worker 2%)[22m
```

## T2 gate R2

Web build（vue-tsc含む）成功。関連4ファイルの単体191 passed /0 failed。receipt web-pane-arrangement-t2-web-v2、exit0、12.552秒、SHA256 8baebd3b2757ef5699020ecaa4cf3a7ed6d08de7224fed85b146e2e8cbdf1fbe。decoderの修正前RED1件に対応するケースもGREEN。T2 R2の切断指摘は未修正で、正式受入には数えない。
