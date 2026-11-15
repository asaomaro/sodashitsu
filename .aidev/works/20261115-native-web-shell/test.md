# 検証記録

## T1 current backend契約
- terminal render9成功（current host palette/limitsとquery一致の新1 + 既存8）。初回のBEL/ST期待の誤りはD5、productionは不変更。
- server input codec1成功（canonical URL-safe no-pad、空/不正末尾bits/未知field/nil/8KiB境界/raw0xff/0x00を確認）。
- terminal_streamはunfiltered8を実行、その後current_ws_2を実行。unique9成功。新caseは実WS入力、binary0xff子受信、8KiB/過大拒否、別run拒否、通常query20/秒とは別の入力window、non-input1KiB上限維持。
- runtime real WS input timeout1成功。domain保存をowned gateで止めてinput返答3秒を超えさせ、outcome_unknown後もaccepted入力が一度だけ実行され保存/child/leaseが正常settleすることを確認。
- 上記scoped unique20。terminal/server clippy -D warnings、workspace全target compile/fmt成功。入力以外の無関係な全体testは再実行していない。
- current Python WS client/smokeはnew pane_inputへ直接接続。release実process/独立点検は次に確認する。
- T1 release --server: 最新sourceのHTTP/WS+HTTPS/WSS両process成功。TLS実shell入力はnew pane_inputを直接使用、T1独立点検0件。
