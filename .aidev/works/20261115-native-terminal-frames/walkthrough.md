# レビューガイド: native端末フレーム

旧TextDecoderのBOM除去/置換と任意文字列IDを削除し、SD/version/type/UUID16の20byte headerへ直接置換。input/outputは生bytesを借用、snapshotのみ正のu16寸法とstrict UTF8を検証する。

容量4MiBを確保・追加前に制限し、decodeは容量→header→magic→version→type→UUID→bodyの順。旧形式の判別やfallbackはない。

全Rust consumerをatomic更新し、診断CLIはdebugへ改名、固定FrameError/終了コードを使用。Python smokeはcurrent wireを独立に組み立て、file/hexを実行する。現行configはauth/domain/frameの3入口。旧共通fixture資料は親T3で削除予定で、runtime/native試験から参照しない。

JSON/拡張・実WS/Vue/PTYの結線は後続work。nativeフレームlibraryの受入を製品全体の完了とは扱わない。
