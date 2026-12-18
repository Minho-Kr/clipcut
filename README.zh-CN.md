[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

# clipcut — 不用学 ffmpeg 参数也能快速剪视频

clipcut 是一个小巧的命令行工具,用来驱动你已经安装好的 ffmpeg。你只需说出想要的结果("压到 10 MB 以内"、"把静音部分剪掉"、"只保留这五段"),码率计算、滤镜图和两遍编码都由 clipcut 处理。加上 `--show-cmd`,它会打印实际执行的 ffmpeg 命令,方便学习或复用。

## 杀手级功能

- **压到指定文件大小** — `clipcut fit video.mp4 --preset discord` 用两遍编码压缩到目标大小。预算会扣除音频和容器开销;预算紧张时会自动降低音频码率和分辨率。输出后还会检查大小,如果超出目标,会降低码率再重试一次。预设:`discord`(10 MB)、`email`(25 MB)、`kakao`(300 MB)。
- **自动剪掉静音** — `clipcut silence talk.mp4` 使用 ffmpeg 的 `silencedetect` 分析声音,在每段声音前后保留少量余量以免截断语句,然后输出更紧凑的视频。`--dry-run` 只打印要保留的片段,`--edl-out` 把这些片段保存为可编辑的剪辑清单。
- **剪辑清单(EDL)** — `clipcut edl video.mp4 cuts.txt --chapters` 一条命令就能按文本文件剪出任意多段并拼接,还可以把标签变成章节标记。需要快速无损的版本时用 `--copy`。

## 功能

- `info` — 时长、分辨率、帧率、编码和码率(来自 ffprobe 的 JSON;`--json` 输出原始数据)
- `trim` — 灵活的时间格式(`90`、`90s`、`1:05`、`00:01:05.5`、`1m30s`、`500ms`),起点/终点或起点/时长;默认无损流复制,并提示实际从哪个关键帧开始;需要逐帧精确时用 `--precise`(重新编码)
- `concat` — 检查编码、分辨率、像素格式、帧率和音频格式;一致时无损拼接,否则统一重新编码(用加黑边方式缩放,没有音频的片段补静音)
- `gif` — 两步调色板(`palettegen`/`paletteuse`)生成高质量 GIF,可设 `--fps` 和 `--width`
- `thumbs` — 均匀抽取 N 帧生成缩略图拼版(`-n`、`--cols`、`--width`)
- `audio extract` / `audio mute` — 根据输出扩展名(m4a、mp3、wav、flac、opus)决定格式,无需转换时直接复制音频流
- 通过 `PATH`、`$CLIPCUT_FFMPEG` 或 `--ffmpeg`/`--ffprobe` 查找 ffmpeg/ffprobe
- 除非加 `-y`,否则不会覆盖已有文件,也不允许写到输入文件上
- 支持 Windows、macOS 和 Linux(纯 Rust;需要 ffmpeg 和 ffprobe)

## 安装

需要 [ffmpeg](https://ffmpeg.org)(含 ffprobe)和 Rust 工具链。

```sh
cargo build --release
# 可执行文件:target/release/clipcut(Windows 上为 clipcut.exe)
```

把可执行文件复制到 `PATH` 中的某个目录即可。

## 用法

```sh
clipcut info clip.mp4
clipcut trim clip.mp4 -s 1:05 -e 1:20            # 无损,生成 clip_trim.mp4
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

输出示例:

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

### 剪辑清单格式

```text
# 以 #、// 或 ; 开头的行是注释
0:05-0:12      Intro
1:30+20s       Demo          (起点 + 时长)
2:40-end       Outro         (一直到文件结尾)
```

每行写 `start-end` 或 `start+duration`,后面可以跟一个标签。要一直到文件结尾,在短横线后写 `end` 或留空。各片段按书写顺序拼接。使用 `--chapters` 时,每段会成为一个以标签命名的章节(没有标签时为 "Part N")。

### 说明

- 大小预设使用十进制兆字节(1 MB = 1,000,000 字节),以留出余量。各应用的上传限制可能会变,请以当前限制为准;`--size` 可以填任意值(`8MB`、`8MiB`、`500KB`)。
- 有些邮件服务按附件编码后的大小计算(比文件本身大),所以发邮件时把目标设得比上限稍小(例如 `--size 18MB`)更稳妥。
- `--copy` 模式和默认的 `trim` 是无损的,但只能在关键帧处切割;重新编码的模式可以精确到帧。

## 许可证

可任选 [Apache License 2.0](LICENSE-APACHE) 或 [MIT License](LICENSE-MIT) 使用。
