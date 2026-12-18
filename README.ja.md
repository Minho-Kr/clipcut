[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

# clipcut — ffmpeg のオプションを覚えずにできる手軽な動画編集

clipcut は、すでにインストールされている ffmpeg を操作する小さなコマンドラインツールです。「10 MB に収めたい」「無音部分を切りたい」「この 5 シーンだけ残したい」と指示するだけで、ビットレートの計算、フィルタグラフ、2 パスエンコードは clipcut が引き受けます。`--show-cmd` を付けると実際に実行する ffmpeg コマンドをそのまま表示するので、学習や再利用にも使えます。

## 目玉機能

- **ファイルサイズに収める** — `clipcut fit video.mp4 --preset discord` は 2 パスエンコードで目標サイズに圧縮します。音声とコンテナのオーバーヘッドも計算に含め、予算が厳しいときは音声ビットレートと解像度を自動で下げます。結果も確認し、目標を超えた場合はビットレートを下げて 1 回だけ再試行します。プリセット: `discord`(10 MB)、`email`(25 MB)、`kakao`(300 MB)。
- **無音の自動カット** — `clipcut silence talk.mp4` は ffmpeg の `silencedetect` で音を解析し、言葉が切れないよう音の前後に少し余白を残して、詰めた動画を書き出します。`--dry-run` は残す区間を表示するだけ、`--edl-out` はその区間を編集可能なカットリストとして保存します。
- **カットリスト(EDL)** — `clipcut edl video.mp4 cuts.txt --chapters` はテキストファイルに書いた複数の区間を 1 コマンドで切り出して連結し、ラベルをチャプターマーカーにすることもできます。高速でロスレスな版は `--copy` です。

## 機能

- `info` — 長さ、解像度、fps、コーデック、ビットレート(ffprobe の JSON から。生データは `--json`)
- `trim` — 柔軟な時刻指定(`90`、`90s`、`1:05`、`00:01:05.5`、`1m30s`、`500ms`)、開始/終了または開始/長さ。既定はロスレスのストリームコピーで、実際にどのキーフレームから切れるかを知らせます。フレーム単位で正確に切るなら `--precise`(再エンコード)
- `concat` — コーデック、解像度、ピクセルフォーマット、フレームレート、音声形式を確認し、一致すればロスレスで連結、異なれば共通形式に再エンコードします(レターボックスでサイズ調整、音声のないクリップには無音を追加)
- `gif` — 2 段階パレット(`palettegen`/`paletteuse`)によるきれいな GIF。`--fps` と `--width` を指定可能
- `thumbs` — 均等な間隔で取り出した N 枚のフレームによるコンタクトシート(`-n`、`--cols`、`--width`)
- `audio extract` / `audio mute` — 出力の拡張子(m4a、mp3、wav、flac、opus)で形式を決め、変換が不要ならストリームをそのままコピーします
- ffmpeg/ffprobe を `PATH`、`$CLIPCUT_FFMPEG`、`--ffmpeg`/`--ffprobe` から探します
- `-y` を付けない限り既存ファイルを上書きせず、入力ファイルへの上書きも防ぎます
- Windows、macOS、Linux で動作します(純粋な Rust。ffmpeg と ffprobe が必要)

## インストール

[ffmpeg](https://ffmpeg.org)(ffprobe を含む)と Rust ツールチェーンが必要です。

```sh
cargo build --release
# 実行ファイル: target/release/clipcut (Windows では clipcut.exe)
```

実行ファイルを `PATH` の通ったフォルダにコピーしてください。

## 使い方

```sh
clipcut info clip.mp4
clipcut trim clip.mp4 -s 1:05 -e 1:20            # ロスレス、clip_trim.mp4 を作成
clipcut trim clip.mp4 -s 2.5s -d 4 --precise -o part.mp4
clipcut concat intro.mp4 main.mov outro.avi -o full.mp4
clipcut gif clip.mp4 -s 1 -d 3 --fps 10 --width 320
clipcut thumbs clip.mp4 -n 12 --cols 4
clipcut audio extract clip.mp4 -o voice.mp3
clipcut audio mute clip.mp4
clipcut fit big.mp4 --size 8MB
clipcut fit big.mp4 --preset discord
clipcut silence talk.mp4 --threshold -35 --min-silence 0.6 --pad 0.1
clipcut silence talk.mp4 --dry-run --edl-out talk.edl
clipcut edl video.mp4 cuts.txt --chapters -o highlights.mp4
clipcut --show-cmd trim clip.mp4 -s 2.5 -d 4
```

出力例:

```text
$ clipcut info clip.mp4
File:      clip.mp4 (289.1 KB)
Container: mov,mp4,m4a,3gp,3g2,mj2
Duration:  0:12.000 (12.000 s)
Bitrate:   193 kbps
Video:     h264 1280x720 @ 30.000 fps (yuv420p, 114 kbps)
Audio:     aac 44100 Hz, 1 ch, 69 kbps

$ clipcut fit big.mp4 --size 2MB
Target 2.00 MB for 0:10.000: video 1388 kbps, audio 128 kbps
Pass 1/2 (analysis)…
Pass 2/2 (encode)…
✔ wrote big_2MB.mp4 (1.90 MB of 2.00 MB target, 5.1% of the original)

$ clipcut silence talk.mp4 --dry-run
Listening for silence below -30 dB longer than 0.5s…
Found 3 silent stretch(es).
3 segment(s), 0:06.250 of 0:12.000:
    1  0:00.000 → 0:02.150  (2.15s)
    2  0:03.850 → 0:05.650  (1.80s)
    3  0:08.350 → 0:10.650  (2.30s)
```

### カットリストの書式

```text
# #、//、; で始まる行はコメントです
0:05-0:12      Intro
1:30+20s       Demo          (開始 + 長さ)
2:40-end       Outro         (ファイルの最後まで)
```

各行に `start-end` または `start+duration` を書き、その後に任意のラベルを付けます。ファイルの最後までにするには、ダッシュの後に `end` と書くか空けておきます。区間は書かれた順に連結されます。`--chapters` を付けると、各区間がラベル名のチャプターになります(ラベルがなければ「Part N」)。

### 注意

- サイズのプリセットは安全側に倒して 10 進のメガバイト(1 MB = 1,000,000 バイト)を使います。アプリのアップロード上限は変わることがあるので、最新の上限を確認してください。`--size` には任意の値を指定できます(`8MB`、`8MiB`、`500KB`)。
- メールサービスによっては、添付ファイルをエンコードしたサイズ(元のファイルより大きい)で数えるため、メール用には上限より少し小さめ(例: `--size 18MB`)にすると安全です。
- `--copy` モードと既定の `trim` はロスレスですが、キーフレームの位置でしか切れません。再エンコードするモードはフレーム単位で正確です。

## ライセンス

[Apache License 2.0](LICENSE-APACHE) または [MIT License](LICENSE-MIT) のいずれかを選んで利用できます。
