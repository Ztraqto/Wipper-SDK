# Wipper SDK

[English](README_EN.md)

自作のソフトから [Wipper](https://audio.ztraqto.com/p/wipper) で録画するための SDK です。ソフトのウィンドウと音、
作業のタイムラプスを記録できます。Rust の API (クレート `wipper-sdk`) と、C・C++ や C を呼び出せる言語のための
C の API (`include/wipper_sdk.h`) があります。

| | |
| --- | --- |
| バージョン | 1.1.2 (Wipper 1.1.2 用。1.1.0 でも使えます) |
| Windows | 10 / 11、x64: `wipper_sdk.dll`、`wipper_sdk.dll.lib` |
| macOS | 13 以降、Apple シリコンと Intel: `libwipper_sdk.dylib` |
| ライセンス | MIT。含まれる第三者のソフトは `THIRD-PARTY-NOTICES.txt` |

**C から使うライブラリは [Releases](https://github.com/Ztraqto/Wipper-SDK/releases) からダウンロードしてください。** Rust から使う
方法は [Rust](#rust) にあります。このリポジトリにあるのは SDK のソースで、Wipper 本体と Engine のソースは含みません。

**使う人の PC に Wipper がインストールされている必要があります。** SDK は Wipper の Engine をバックグラウンドで起動し、
画面の取り込みとエンコードは Engine が行います。すべて PC の中で完結し、SDK はネットワークを使いません。

> macOS 用のライブラリは Windows 上でビルドと検査をしたもので、Mac の実機ではまだ動かしていません。署名はアドホックだけで
> 公証はしていないので、ソフトと一緒に署名してください。Windows 用のライブラリは署名していません。

## できること

| 機能 | C の関数 |
| --- | --- |
| ソフトの録画 (ウィンドウ・モニター・範囲、ソフトの音か PC の音) | `wipper_recorder_*`、`wipper_audio_sender_*` |
| ソフトでの作業のタイムラプス (何回かに分けた作業でも 1 本) | `wipper_recorder_start_timelapse`、`..._stop_timelapse`、`..._timelapse_status` |
| タイムラプスの一覧・照合・1 本の動画への書き出し | `wipper_timelapses`、`wipper_timelapse_check`、`wipper_timelapse_export`、`wipper_export_*` |
| Wipper の音を受け取る | `wipper_instances`、`wipper_receiver_*` |
| DAW から、中の Wipper プラグインを操作 | `wipper_host_*` |
| Engine を先に起動しておく | `wipper_engine_start`、`wipper_engine_running` |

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
- Rust 1.99 以降が必要です。crates.io にはありません。共有メモリには、公開されている
  [Ferritron](https://github.com/Ztraqto/Ferritron) (Apache-2.0) を使います。
- `crates/wipper-protocol` は SDK と Wipper の間の取り決めです。Wipper に合わせて変わるので、直接は使わず `wipper-sdk` を使ってください。
- 全体の例は [examples/record.rs](examples/record.rs) にあります: `cargo run --example record`。

## DAW

`wipper_host_register` のあと、DAW の中の Wipper プラグインは DAW が指定したウィンドウを録画し、`wipper_host_send` で操作できます。
タイムラプスの操作 (`WIPPER_ACTION_TIMELAPSE_*`) には Wipper **1.1.2 以降**が必要です。それより前の Wipper では無視されます。

## C のプログラムのビルド

Windows (MSVC)。`wipper_sdk.dll` をソフトと同じフォルダーに置きます。Visual C++ の再頒布可能パッケージは要りません。

```bat
cl /utf-8 /I include examples\record.c lib\wipper_sdk.dll.lib
```

macOS。ライブラリはソフトの `Contents/Frameworks` に入れます。

```sh
clang -I include examples/record.c lib/libwipper_sdk.dylib -Wl,-rpath,@executable_path/../Frameworks -o record
```

バンドルにせずサンプルを試すときは、代わりに `-Wl,-rpath,@executable_path/lib` を使ってください。

ライブラリ自体をビルドするには: `cargo rustc --release --lib --crate-type cdylib`。
