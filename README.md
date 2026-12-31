# Wipper SDK

[English](README_EN.md)

自作のアプリから [Wipper](https://audio.ztraqto.com/p/wipper) で録画するための SDK です。アプリのウィンドウや音声、
作業のタイムラプスを記録できます。Rust API (`wipper-sdk` クレート) と、C / C++ や C API を呼び出せる言語向けの
C API (`include/wipper_sdk.h`) を提供しています。

| | |
| --- | --- |
| バージョン | 1.1.3 (Engine 1.1.3 同梱) |
| Windows | 10 / 11、x64: `wipper_sdk.dll`、`wipper_sdk.dll.lib`、`wipper-engine.exe` |
| macOS | 13 以降、Apple シリコン / Intel: `libwipper_sdk.dylib`、`wipper-engine` |
| ライセンス | ソースコードは MIT ([LICENSE](LICENSE))。`lib` 内のビルド済みファイルは[利用規約](TERMS.md) (無料で再配布できます) |

**ライブラリと Engine は [Releases](https://github.com/Ztraqto/Wipper-SDK/releases) からダウンロードしてください。** Rust から使う
場合も、Engine はこちらから取得します ([Rust](#rust))。このリポジトリには SDK のソースコードのみを収録しています。
Engine の実行ファイルや、Wipper 本体および Engine のソースコードは含まれていません。

キャプチャとエンコードは、SDK がバックグラウンドで起動する Wipper の Engine が行います。**Engine はアプリに同梱して
配布してください。ユーザーが Wipper をインストールする必要はありません** ([アプリに同梱するファイル](#アプリに同梱するファイル))。
処理はすべてローカルで完結し、SDK はネットワークを使用しません。

> macOS 用ファイルは Windows 上でビルドおよび検証を行っており、Mac 実機での動作確認はまだ行っていません。アドホック署名のみで、
> 公証は行っていません。Windows 用ファイルは未署名です。

## できること

| 機能 | C 関数 |
| --- | --- |
| アプリの録画 (ウィンドウ・モニター・指定範囲。音声はアプリ音声・システム音声・なしから選択) | `wipper_recorder_*`、`wipper_audio_sender_*` |
| アプリ上の作業のタイムラプス記録 (複数セッションにまたがる作業も 1 本に記録) | `wipper_recorder_start_timelapse`、`..._stop_timelapse`、`..._timelapse_status` |
| タイムラプスの一覧取得・照合・1 本の動画への書き出し | `wipper_timelapses`、`wipper_timelapse_check`、`wipper_timelapse_export`、`wipper_export_*` |
| Wipper 音声の受信 (Wipper プラグイン、または SDK で録画中の他アプリから) | `wipper_instances`、`wipper_receiver_*` |
| DAW 内の Wipper プラグイン操作 (Wipper のインストールが必要) | `wipper_host_*` |
| Engine の事前起動 | `wipper_engine_start`、`wipper_engine_running` |

## アプリに同梱するファイル

ダウンロードした zip に含まれる次のファイルを、アプリに同梱してください。

| ファイル | 配置場所 |
| --- | --- |
| `lib` 内の SDK ライブラリ (`wipper_sdk.dll` / `libwipper_sdk.dylib`) ※Rust では不要 | 実行ファイルと同じフォルダー / `Contents/Frameworks` |
| `lib` 内の Engine (`wipper-engine.exe` / `wipper-engine`) | SDK ライブラリまたは実行ファイルと同じフォルダー |
| `THIRD-PARTY-NOTICES.txt`、`ENGINE-THIRD-PARTY-NOTICES.txt` (Rust では `LICENSE` も) | アプリのライセンス表示と併せて配置 |

```text
Windows                          macOS
My App\                          My App.app/Contents/
  My App.exe                       MacOS/My App
  wipper_sdk.dll                   Helpers/wipper-engine
  wipper-engine.exe                Frameworks/libwipper_sdk.dylib
```

**アプリに同梱した Wipper SDK のバージョンを、ユーザーが見つけられる場所に明記してください** ([利用規約](TERMS.md)の条件です)。
バージョン情報画面、マニュアル、製品ページなど、いずれか 1 か所でかまいません。

```text
この製品は Wipper SDK 1.1.3 を使用しています。
```

- Engine は、SDK ライブラリと同じフォルダー、実行ファイルと同じフォルダーの順に検索します。macOS のアプリバンドル内では、
  `Contents` 以下の `MacOS`・`Helpers`・`Frameworks` のいずれに配置してもかまいません。カレントディレクトリや `PATH` は検索しません。
- **ユーザーが Wipper をインストールしている場合**は、アプリ同梱の Engine とインストール済みの Engine のうち、新しいバージョンが
  起動します。両者が同じバージョンの場合や、インストール済みの Engine に必要な Visual C++ ランタイムが PC にない場合は、
  アプリ同梱の Engine が使われます。録画用 Engine は同時に 1 つだけ起動し、すべてのアプリと Wipper で共有されます
  (タイムラプス用 Engine は別プロセスで、こちらも同時に 1 つだけです)。すでに起動している場合は、バージョンが異なっていてもそのプロセスを使用します。
- **Windows**: どちらのファイルにも C ランタイムが組み込まれているため、Visual C++ 再頒布可能パッケージは不要です。Engine は Wipper 1.1.3 の
  ソースコードから、ランタイムを含めてビルドしたものです。
  Windows の N エディションでは、Media Feature Pack が必要です。
- **Windows**: どちらのファイルも未署名です。アプリと一緒に署名できます。
- **macOS**: Engine と SDK ライブラリにアプリと同じ Developer ID で署名したうえで (Hardened Runtime を有効にしてください)、
  アプリ全体を署名・公証してください。Engine には実行権限が必要です (`chmod +x`)。
- **macOS の画面収録の許可**: 許可の対象は Engine ではなく、Engine を起動したアプリです。許可を求める画面はシステムが表示します。許可後、アプリの
  再起動が必要になる場合があります。マイク音声も録音する場合は、アプリの `Info.plist` に `NSMicrophoneUsageDescription` を追加し、
  アプリと Engine の署名に `com.apple.security.device.audio-input` を付与してください。

## Engine の更新

SDK は、アプリ同梱の Engine とインストール済みの Wipper の Engine のうち、最も新しいバージョンを起動します。アプリを更新しなくても、
ユーザーは次のいずれかの方法で Engine を更新できます。

- **Wipper をインストールまたはアップデートする** (Windows / macOS): 次回の Engine 起動時から、新しいバージョンが使用されます。
- **アプリ同梱の Engine を置き換える** (Windows):
  1. Engine を使用するアプリ (Wipper を使用している DAW を含む) をすべて終了し、数秒待ちます。タスク マネージャーに `wipper-engine.exe` が
     残っていないことを確認してください。
  2. [Releases](https://github.com/Ztraqto/Wipper-SDK/releases) の新しい zip の `lib` にある `wipper-engine.exe` で、アプリの
     フォルダー内の同名ファイルを上書きします。`Program Files` 配下では管理者権限が必要です。

macOS では、署名済みの `.app` 内のファイルを置き換えると署名が破損します。Wipper をインストールするか、開発者がアプリを
アップデートしてください。

開発者向け: `wipper_recorder_set_engine_path` などで Engine のパスを指定するか、環境変数 `WIPPER_ENGINE` を設定すると、最新の
Engine を自動選択する動作が無効になります。配布するアプリでは、どちらも指定しないでください。

## 録画

```c
WipperRecorder* recorder = wipper_recorder_new("My App");
wipper_recorder_set_target(recorder, WIPPER_TARGET_OWN_WINDOW, 0, 0, NULL); /* 既定 */
wipper_recorder_set_audio_source(recorder, WIPPER_AUDIO_SYSTEM);            /* アプリ自身の音声も送信可能 */

wipper_recorder_start(recorder, NULL);   /* すぐに戻る */
WipperStatus status = {sizeof status};
wipper_recorder_status(recorder, &status); /* STARTING のあと RECORDING。失敗理由は status.error */

wipper_recorder_stop(recorder);          /* 保存完了後、status.file に動画パスが入る */
wipper_recorder_free(recorder);
```

- 各関数は `WIPPER_OK` または負の `WIPPER_ERROR_*` を返します。エラーの詳細は `wipper_last_error()` で取得できます。
- 開始・停止・一時停止・再開は非同期で実行されます。結果は `wipper_recorder_status` で確認してください。同時に実行できる操作は
  レコーダーごとに 1 つまで、録画は PC 全体で同時に 1 本までです。
- `WipperQuality` や出力先フォルダーで 0 または NULL を指定した項目には、ユーザーの Wipper 設定が使われます。SDK がユーザーの設定を変更することはありません。
  マウスポインター (`cursor`) だけは 0 が「非表示」なので、ユーザーの設定を使う場合は -1 を指定してください。
- `WipperQuality` の `keyframe_seconds` でキーフレームの最大間隔 (秒) を、`constant_rate` で固定フレームレート
  (`WIPPER_CONSTANT_RATE_ON` / `WIPPER_CONSTANT_RATE_OFF`) を指定できます (SDK 1.1.3 以降)。以前のヘッダーでビルドしたアプリも、
  再ビルドせずに新しいライブラリで動作します。
- アプリ自身の音声を録音するには、`wipper_audio_sender_new` で送信側を作成し、オーディオスレッドから `wipper_audio_sender_write` を
  呼び出します。この関数はブロックせず、メモリ確保も行いません。これ以外の関数はオーディオスレッドから呼び出さないでください。
- 映像だけを録画するには、音声ソースに `WIPPER_AUDIO_NONE` を指定します (SDK 1.1.3 以降)。音声トラックのない動画になり、ユーザーのマイクも
  録音されません。無音のデータを送る必要はありません。Engine 1.1.3 以降が必要です。古い Engine がすでに起動している場合は録画を開始せず、
  理由が `status.error` に入ります。
- macOS では、システムがユーザーにアプリへの画面収録の許可を求めます。

全体のサンプルは [examples/record.c](examples/record.c) にあります。

## タイムラプス

```c
WipperTimelapse lapse = {sizeof lapse};
lapse.id = "5f0c1f0e-6f7e-4b1c-9f59-3a1f0f0c2b7d"; /* ドキュメントと一緒に保存しておく */
lapse.name = "My Song";
lapse.mode = WIPPER_TIMELAPSE_FAST;                /* 音声付きの等倍は _FULL */
wipper_recorder_start_timelapse(recorder, &lapse);

WipperExportOptions options = {sizeof options};
options.id = lapse.id;
WipperExport* video = wipper_timelapse_export(&options);
WipperExportStatus made = {sizeof made};
wipper_export_status(video, &made); /* 1 秒ごとを目安に確認: made.state、made.progress、made.file */
```

- 次回以降のセッションで同じ `id` を指定すると、そのタイムラプスの続きとして記録されます。書き出しを行うと全体が 1 本の動画にまとまり、
  記録中でも実行できます。
- 記録されるのは、アプリ (またはそのアプリから起動されたアプリ) が前面にある間だけです。高速モード (`WIPPER_TIMELAPSE_FAST`) では、
  画面に変化がない間も記録が止まります。
- PC 全体で同時に記録できるタイムラプスは、先に要求された 1 つだけです。それ以外は待機状態になります (`WIPPER_TIMELAPSE_OTHER`)。
- 通常の録画と併用できます。

## Rust

```toml
[dependencies]
wipper-sdk = { git = "https://github.com/Ztraqto/Wipper-SDK", tag = "v1.1.3" }
```

```rust
use wipper_sdk::{AudioSource, Recorder, timelapse::Timelapse};

let recorder = Recorder::new("My App")?;
recorder.set_audio_source(AudioSource::System);
recorder.start()?;                 // すぐに戻る
let status = recorder.status();    // state、file、error
recorder.stop()?;                  // 保存完了後、status.file に動画パスが入る

recorder.start_timelapse(&Timelapse { id: "my-song-1".into(), ..Default::default() })?;
```

- C API の機能はすべて利用できます (`Recorder`、`AudioSender`、`timelapse`、`receiver`、`Host`、`engine`)。ドキュメントは
  ソースコード内にあります (英語): `cargo doc --open -p wipper-sdk`。
- Engine は [Releases](https://github.com/Ztraqto/Wipper-SDK/releases) の zip の `lib` から取得し、ビルドした実行ファイルと同じフォルダー
  (開発中は `target/debug`) に配置してください。開発中は、環境変数 `WIPPER_ENGINE` でパスを指定することもできます。
- Rust 1.99 以降が必要です。crates.io には公開されていません。共有メモリには、公開されている
  [Ferritron](https://github.com/Ztraqto/Ferritron) (Apache-2.0) を使用しています。
- `crates/wipper-protocol` は SDK と Wipper 間のプロトコル定義です。Wipper 本体の変更に合わせて変わるため、直接は使わず `wipper-sdk` を使用してください。
- 全体のサンプルは [examples/record.rs](examples/record.rs) にあります: `cargo run --example record` (Engine は `target/debug/examples` に配置してください)。

## DAW

この機能のみ、ユーザーの PC に Wipper プラグインがインストールされている必要があります。`wipper_host_register` を呼び出すと、
DAW 内の Wipper プラグインが DAW の指定したウィンドウを録画するようになります。また、`wipper_host_send` でプラグインを操作できます。
タイムラプス操作 (`WIPPER_ACTION_TIMELAPSE_*`) には Wipper **1.1.2 以降**が必要です。それより古いバージョンでは無視されます。

## C プログラムのビルド

Windows (MSVC) の場合、`lib` 内の `wipper_sdk.dll` と `wipper-engine.exe` を、ビルドした実行ファイルと同じフォルダーに配置します。

```bat
cl /utf-8 /I include examples\record.c lib\wipper_sdk.dll.lib
```

macOS の場合、ライブラリはアプリの `Contents/Frameworks` に、Engine は `Contents/Helpers` に配置します。

```sh
clang -I include examples/record.c lib/libwipper_sdk.dylib -Wl,-rpath,@executable_path/../Frameworks -o record
```

バンドル化せずにサンプルを試す場合は、代わりに `-Wl,-rpath,@executable_path/lib` を指定してください (`lib` には両方のファイルが入っています)。

ライブラリ自体をビルドする場合は、`cargo rustc --release --lib --crate-type cdylib` を実行します。
