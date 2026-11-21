# 検証 · 開発Webアプリの準備依頼

## T1 · 準備・取得・取消の型

`cargo test --offline --locked -p sodashitsu-protocol --features json --lib web_preview` の9試験が成功した。対象・候補ID・期待世代と表示先IDを照合し、正規でないID、余分なホスト・ポート・URL・コマンドを拒否する。空と一候補の応答、80文字がJSONで最大に展開される場合を含むサイズ上限を確認した。同じ欄を使う既存の候補停止・削除とヘルパー要求も成功した。ログは `/tmp/soda-native-preview-open-t1.log`。
