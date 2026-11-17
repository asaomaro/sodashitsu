# T1限定規則表

全てactual LiveSessionへのVT fixtureで検証する。screen inferenceであり、種類はT3の実processから供給する。CLIの全version/言語/幅への対応保証ではない。

| 種類 | 正の形 | 追加条件 | 反例 |
|---|---|---|---|
| Codex idle | 空`› `、後方は`? for shortcuts`だけ | cursorがprompt列2、wrap無し | typed prompt/別cursor/footer無し/中断/auth/transcript |
| Claude idle | 同幅ではなく3文字以上の水平線に挟まれた空`❯ `、後方footerだけ | cursorがprompt列2、wrap無し | typed prompt/箱不足/別cursor/footer無し |
| Codex working | composer直前の`•`/`◦`、labelと有限h/m/s timer、interrupt suffix | 現行空composer/そのfooterも必要 | 不正timer/引用/中断/単なる語/過去history |
| Claude working | composer箱直前の固定star、labelとtimer/interrupt suffix | 現行空composer箱/そのfooterも必要 | 同上、認証/描画途中 |
| 各blocked | 種別ごとの質問＋選択2行＋confirm/cancel footerの完全一致 | cursorは選択行、後方余剰無し、busyと矛盾無し | yes/no文章、footer不足/違うcursor/busy併存 |
| 他kind/その他 | unknown | OSC title/無一致でidleを作らない | 誤ったkind/別buffer/旧history |

現在prompt/box/permissionの複製自体は通常プロセスにも描けるため、この検出は真正性/入力許可の証明ではない。通常文中の`Working`だけはworkingの根拠にならないが、他の空composer条件を満たす場合のidle推定を妨げない。

T3一次確認補足: Codex公式`ui_consts.rs`はlive/footerのgutterを2列と定義し、`bottom_pane/footer.rs`がその字下げを付け、`status_indicator_widget.rs`がtimer/interruptを描く。Rootが原文を直読。footer/busy行のleading ASCII spaceだけを許し、prompt位置/typed text/extra footerの条件は緩めない。現行の任意statusline/agents/mode/custom key/幅で形が変わる場合はunknown。旧Node wire/quirkの互換ではない。
