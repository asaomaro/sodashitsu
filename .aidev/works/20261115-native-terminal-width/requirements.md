# 要件: 端末のnative文字幅へ統一

## 背景 / 課題
利用者が互換処理を不要と指定。親N0a/N0bは完了。端末には旧xterm Unicode6/11の幅profileとtable、対応oracle試験が残る。charterなし、native-sodashitsu T3の最初のleaf。

## 目的 / ゴール
新規Rust端末が単一のnative文字幅で動作し、旧Node幅選択やtableを持たず、通常のUnicode/結合文字/全角・応答所有/有限資源とcompact Cellを保つ状態。

## ユーザーストーリー
- US1: 新規利用者としてRust端末を旧xtermへの一致に縛らず使いたい。不要な幅の選択と保守対象を減らせるから。（AC1, AC2）
- US2: 開発者として正常な端末と資源測定を確認したい。既存のセル圧縮や応答の二重送信防止を壊したくないから。（AC2, AC3）

## 対象範囲
terminal WidthProfile/Config.width/table、owned kernelのcompatibility_width hookを削除し、既存unicode-widthの通常判定へ。旧幅oracle試験を外しnative Unicode/状態/役割の必要試験へ置換、smoke/engine probeとperformance probe consumerを直接更新。幅専用旧table/capture artifactとcurrent資料も整理する。

他のxterm state/query/parser/metadata quirk、legacy alias、旧tools/台帳全体の撤去は次leafで扱い、親T3を未完了と明記する。VT機能自体を「互換」という語だけで削除しない。現在の有限Sessionを製品liveへ直接つながず、compact16byte Cellと通常Owner/Replicaを維持する。converter/旧幅aliasは作らない。

## 機能 / 非機能要件
- F1: 幅profile API/選択/旧table/hookを物理削除、native kernelのunicode-width判定だけを使う。
- F2: 文字幅/結合/全角/resize/checkpointとOwner/Replicaの通常動作、有界入力/応答/観測を検証し、旧oracle一致を受入に使わない。
- F3: engine probeはnative幅だけを報告し、参考Node測定のprofile選択と区別する。古いhandshakeを推測するfallbackなし、正式性能合格とは扱わない。
- F4: full/autonomous aidev、root実装、重要taskcheck/cross/fresh final/外部smoke、task別local commit、途中pushなし、元repo/実state/稼働環境不変更。

## 完了条件
- [ ] AC1: 旧幅profile/table/hookと専用artifactが存在せず、全consumerが単一native幅へ直接更新される。
- [ ] AC2: native文字/状態/役割/予算/Cell16byteの必要検証と全consumer staticが成功し、他の端末quirk撤去の残存範囲が明記される。
- [ ] AC3: native端末smoke/測定probeが起動し、外部committed smokeと独立review/local着地を通過する。正式製品/OS性能や親T3全体は未完了。

## 調査事項
rootがkernel既定のUnicode幅処理、全WidthProfile/Config/幅table consumer、oracleのnormal機能、probeの入力/handshake/出力期待値を直読し、次leafと分割可能な境界を確定する。
