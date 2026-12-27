# Wipper SDK

[English](README_EN.md)

自作のソフトから [Wipper](https://audio.ztraqto.com/p/wipper) で録画するための SDK です。ソフトのウィンドウと音、
作業のタイムラプスを記録できます。Rust の API (クレート `wipper-sdk`) と、C・C++ や C を呼び出せる言語のための
C の API (`include/wipper_sdk.h`) があります。

| | |
| --- | --- |
| バージョン | 1.1.2 (Engine 1.1.2 入り) |
| Windows | 10 / 11、x64: `wipper_sdk.dll`、`wipper_sdk.dll.lib`、`wipper-engine.exe` |
| macOS | 13 以降、Apple シリコンと Intel: `libwipper_sdk.dylib`、`wipper-engine` |
| ライセンス | ソースコードは MIT ([LICENSE](LICENSE))。`lib` のビルド済みのファイルは[利用規約](TERMS.md) (無料で再配布できます) |

**ライブラリと Engine は [Releases](https://github.com/Ztraqto/Wipper-SDK/releases) からダウンロードしてください。** Rust から使う
ときも、Engine はここから取ります ([Rust](#rust))。このリポジトリにあるのは SDK のソースで、Engine の実行ファイルと、
Wipper 本体と Engine のソースは含みません。

画面の取り込みとエンコードは、SDK がバックグラウンドで起動する Wipper の Engine が行います。**Engine はソフトと一緒に
配ってください。使う人が Wipper をインストールする必要はありません** ([ソフトと一緒に配るもの](#ソフトと一緒に配るもの))。
すべて PC の中で完結し、SDK はネットワークを使いません。

> macOS 用のファイルは Windows 上でビルドと検査をしたもので、Mac の実機ではまだ動かしていません。署名はアドホックだけで
> 公証はしていません。Windows 用のファイルは署名していません。

## できること

| 機能 | C の関数 |
| --- | --- |
| ソフトの録画 (ウィンドウ・モニター・範囲、ソフトの音か PC の音) | `wipper_recorder_*`、`wipper_audio_sender_*` |
| ソフトでの作業のタイムラプス (何回かに分けた作業でも 1 本) | `wipper_recorder_start_timelapse`、`..._stop_timelapse`、`..._timelapse_status` |
| タイムラプスの一覧・照合・1 本の動画への書き出し | `wipper_timelapses`、`wipper_timelapse_check`、`wipper_timelapse_export`、`wipper_export_*` |
| Wipper の音を受け取る (Wipper プラグインか、SDK で録画するほかのソフトから) | `wipper_instances`、`wipper_receiver_*` |
| DAW から、中の Wipper プラグインを操作 (Wipper のインストールが必要) | `wipper_host_*` |
| Engine を先に起動しておく | `wipper_engine_start`、`wipper_engine_running` |

## ソフトと一緒に配るもの

ダウンロードした zip の中の、次のファイルをソフトに入れてください。

| ファイル | 置き場所 |
| --- | --- |
| `lib` の SDK のライブラリ (`wipper_sdk.dll` / `libwipper_sdk.dylib`)。Rust では不要 | ソフトの隣 / `Contents/Frameworks` |
| `lib` の Engine (`wipper-engine.exe` / `wipper-engine`) | SDK のライブラリかソフトの隣 |
| `THIRD-PARTY-NOTICES.txt`、`ENGINE-THIRD-PARTY-NOTICES.txt` (Rust では `LICENSE` も) | ソフトのライセンス表示 |

```text
Windows                          macOS
My App\                          My App.app/Contents/
  My App.exe                       MacOS/My App
  wipper_sdk.dll                   Helpers/wipper-engine
  wipper-engine.exe                Frameworks/libwipper_sdk.dylib
```

**ソフトに入れた Wipper SDK のバージョンを、使う人が見つけられる場所に書いてください** ([利用規約](TERMS.md)の条件です)。
バージョン情報の画面、説明書、製品ページなど、どこか 1 か所でかまいません。

```text
この製品は Wipper SDK 1.1.2 を使用しています。
```

- Engine は、SDK のライブラリの隣、ソフトの隣の順に探します。macOS のバンドルの中では、`Contents` の `MacOS`・`Helpers`・
  `Frameworks` のどこに置いてもかまいません。今いるフォルダーや `PATH` は探しません。
- **使う人が Wipper をインストールしているとき**は、ソフトの Engine とインストールされた Engine の新しいほうを起動します。同じ
  バージョンのときと、インストールされた Engine に必要な Visual C++ のランタイムが PC にないときは、ソフトのほうです。録画用の Engine は
  同時に 1 つだけ動き、すべてのソフトと Wipper が一緒に使います (タイムラプス用の Engine は別のプロセスで、これも 1 つだけです)。
  もう動いているときは、バージョンが違ってもそれを使います。
- **Windows**: どちらのファイルにも C のランタイムが入っているので、Visual C++ の再頒布可能パッケージは要りません。Engine は Wipper 1.1.2 の
  ソースから、ランタイムを含めて SDK 用にビルドしたものです。Wipper 1.1.2 のインストーラーに入っている Engine とは SHA-256 が違います。
  Windows の N エディションでは、Media Feature Pack が必要です。
- **Windows**: どちらのファイルも署名していません。ソフトと一緒に署名できます。
- **macOS**: Engine と SDK のライブラリに、ソフトと同じ Developer ID で署名してから (Hardened Runtime を有効に)、ソフト全体を
  署名・公証してください。Engine には実行権限が必要です (`chmod +x`)。
- **macOS の画面収録の許可**は、Engine ではなく、Engine を起動したソフトに対してシステムがユーザーに尋ねます。許可したあと、ソフトの
  再起動が必要なことがあります。マイクも録るときは、ソフトの `Info.plist` に `NSMicrophoneUsageDescription` を入れ、
  ソフトと Engine の署名に `com.apple.security.device.audio-input` を付けてください。

## Engine の更新

SDK は、ソフトの Engine とインストールされた Wipper の Engine のうち、いちばん新しいものを起動します。ソフトを作り直さなくても、
使う人が次のどちらかで Engine を新しくできます。

- **Wipper をインストールするか、アップデートする** (Windows・macOS): 次に Engine が起動するときから、新しいほうが使われます。
- **ソフトの Engine を置き換える** (Windows):
  1. Engine を使うソフト (Wipper を入れた DAW も) をすべて終了し、数秒待ちます。タスク マネージャーに `wipper-engine.exe` が
     残っていないことを確かめます。
  2. [Releases](https://github.com/Ztraqto/Wipper-SDK/releases) の新しい zip の `lib` にある `wipper-engine.exe` を、ソフトの
     フォルダーの同じ名前のファイルに上書きします。`Program Files` の中では管理者の権限が必要です。

macOS では、署名された `.app` の中のファイルを置き換えると署名が壊れます。Wipper をインストールするか、開発者がソフトを
アップデートしてください。

開発者の方へ: `wipper_recorder_set_engine_path` などで Engine の場所を指定するか、環境変数 `WIPPER_ENGINE` を設定すると、いちばん
新しい Engine を選ぶ動作は行われません。配布するソフトでは、どちらも指定しないでください。

## 録画

```c
WipperRecorder* recorder = wipper_recorder_new("My App");
wipper_recorder_set_target(recorder, WIPPER_TARGET_OWN_WINDOW, 0, 0, NULL); /* 既定 */
wipper_recorder_set_audio_source(recorder, WIPPER_AUDIO_SYSTEM);            /* 自分の音を送ることもできる */

wipper_recorder_start(recorder, NULL);   /* すぐに戻る */
WipperStatus status = {sizeof status};
wipper_recorder_status(recorder, &status); /* STARTING のあと RECORDING。失敗の理由は status.error */

wipper_recorder_stop(recorder);          /* 保存が終わると status.file が動画のパス */
wipper_recorder_free(recorder);
```

- 関数は `WIPPER_OK` か負の `WIPPER_ERROR_*` を返します。理由は `wipper_last_error()` でわかります。
- 開始・停止・一時停止・再開は非同期です。結果は `wipper_recorder_status` で確かめてください。操作はレコーダーごとに 1 つずつ、
  録画は PC で同時に 1 本です。
- `WipperQuality` や保存先で 0 か NULL にした項目は、ユーザーの Wipper の設定に従います。SDK はユーザーの設定を変えません。
- ソフト自身の音を録るには `wipper_audio_sender_new` を作り、オーディオスレッドから `wipper_audio_sender_write` を呼びます。
  この関数は待たず、メモリも確保しません。ほかの関数はオーディオスレッドから呼ばないでください。
- macOS では、ソフトに画面収録を許可するかをシステムがユーザーに尋ねます。

全体の例は [examples/record.c](examples/record.c) にあります。

## タイムラプス

```c
WipperTimelapse lapse = {sizeof lapse};
lapse.id = "5f0c1f0e-6f7e-4b1c-9f59-3a1f0f0c2b7d"; /* ドキュメントと一緒に保存しておく */
lapse.name = "My Song";
lapse.mode = WIPPER_TIMELAPSE_FAST;                /* 音つきの等倍は _FULL */
wipper_recorder_start_timelapse(recorder, &lapse);

WipperExportOptions options = {sizeof options};
options.id = lapse.id;
WipperExport* video = wipper_timelapse_export(&options);
WipperExportStatus made = {sizeof made};
wipper_export_status(video, &made); /* 1 秒おきくらいに: made.state、made.progress、made.file */
```

- 次に起動したときも同じ `id` を渡すと、同じタイムラプスの続きになります。書き出しは全体を 1 本の動画にし、記録中でもできます。
- 記録するのは、ソフト (とそれが起動したソフト) が手前にある間だけです。早送りのものは、画面が変わらない間も待ちます。
- 記録できるタイムラプスは PC で同時に 1 つで、先に頼まれたものです。ほかは待ちます (`WIPPER_TIMELAPSE_OTHER`)。
- 通常の録画と同時に使えます。

## Rust

```toml
[dependencies]
wipper-sdk = { git = "https://github.com/Ztraqto/Wipper-SDK", tag = "v1.1.2" }
```

```rust
use wipper_sdk::{AudioSource, Recorder, timelapse::Timelapse};

let recorder = Recorder::new("My App")?;
recorder.set_audio_source(AudioSource::System);
recorder.start()?;                 // すぐに戻る
let status = recorder.status();    // state、file、error
recorder.stop()?;                  // 保存が終わると status.file が動画のパス

recorder.start_timelapse(&Timelapse { id: "my-song-1".into(), ..Default::default() })?;
```

- C の API でできることはすべてできます: `Recorder`、`AudioSender`、`timelapse`、`receiver`、`Host`、`engine`。説明はソースの中に
  あります (英語): `cargo doc --open -p wipper-sdk`。
- Engine は [Releases](https://github.com/Ztraqto/Wipper-SDK/releases) の zip の `lib` から取り、ビルドしたソフトの隣 (開発中は `target/debug`) に
  置いてください。開発中は、環境変数 `WIPPER_ENGINE` で場所を指定することもできます。
- Rust 1.99 以降が必要です。crates.io にはありません。共有メモリには、公開されている
  [Ferritron](https://github.com/Ztraqto/Ferritron) (Apache-2.0) を使います。
- `crates/wipper-protocol` は SDK と Wipper の間の取り決めです。Wipper に合わせて変わるので、直接は使わず `wipper-sdk` を使ってください。
- 全体の例は [examples/record.rs](examples/record.rs) にあります: `cargo run --example record` (Engine は `target/debug/examples` に置きます)。

## DAW

ここだけは、使う人の PC に Wipper プラグインが必要です。`wipper_host_register` のあと、DAW の中の Wipper プラグインは DAW が
指定したウィンドウを録画し、`wipper_host_send` で操作できます。
タイムラプスの操作 (`WIPPER_ACTION_TIMELAPSE_*`) には Wipper **1.1.2 以降**が必要です。それより前の Wipper では無視されます。

## C のプログラムのビルド

Windows (MSVC)。`lib` の `wipper_sdk.dll` と `wipper-engine.exe` を、できたソフトと同じフォルダーに置きます。

```bat
cl /utf-8 /I include examples\record.c lib\wipper_sdk.dll.lib
```

macOS。ライブラリはソフトの `Contents/Frameworks` に、Engine は `Contents/Helpers` に入れます。

```sh
clang -I include examples/record.c lib/libwipper_sdk.dylib -Wl,-rpath,@executable_path/../Frameworks -o record
```

バンドルにせずサンプルを試すときは、代わりに `-Wl,-rpath,@executable_path/lib` を使ってください (`lib` にはどちらも入っています)。

ライブラリ自体をビルドするには: `cargo rustc --release --lib --crate-type cdylib`。
