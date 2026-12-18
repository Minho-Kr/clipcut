[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

# clipcut — ffmpeg 옵션을 몰라도 되는 간편 영상 편집

clipcut은 이미 설치된 ffmpeg를 대신 다뤄 주는 작은 명령줄 도구예요. "10MB에 맞춰 줘", "조용한 부분은 잘라 줘", "이 다섯 장면만 남겨 줘"처럼 원하는 걸 말하면 비트레이트 계산, 필터 그래프, 2패스 인코딩은 clipcut이 알아서 처리해요. `--show-cmd`를 붙이면 실제로 실행하는 ffmpeg 명령을 그대로 보여 주니까, 보고 배우거나 다시 쓸 수도 있어요.

## 핵심 기능

- **파일 크기에 맞추기** — `clipcut fit video.mp4 --preset discord`는 2패스 인코딩으로 목표 크기에 맞춰 압축해요. 오디오와 컨테이너 오버헤드까지 계산에 넣고, 용량이 빠듯하면 오디오 비트레이트와 해상도를 자동으로 낮춰요. 결과도 확인해서 목표보다 크면 비트레이트를 낮춰 한 번 더 시도해요. 프리셋: `discord`(10MB), `email`(25MB), `kakao`(300MB).
- **무음 자동 컷** — `clipcut silence talk.mp4`는 ffmpeg의 `silencedetect`로 소리를 분석하고, 말이 잘리지 않도록 소리 앞뒤에 여유를 조금 남긴 채 더 촘촘한 영상을 만들어요. `--dry-run`은 남길 구간만 출력하고, `--edl-out`은 그 구간을 편집 가능한 컷 목록으로 저장해요.
- **컷 목록(EDL)** — `clipcut edl video.mp4 cuts.txt --chapters`는 텍스트 파일에 적힌 여러 구간을 명령 한 번으로 잘라 이어 붙이고, 라벨을 챕터 마커로 만들 수도 있어요. 빠르고 무손실인 버전은 `--copy`를 쓰세요.

## 기능

- `info` — 길이, 해상도, fps, 코덱, 비트레이트(ffprobe JSON 기반, 원본 데이터는 `--json`)
- `trim` — 다양한 시간 형식(`90`, `90s`, `1:05`, `00:01:05.5`, `1m30s`, `500ms`), 시작/끝 또는 시작/길이 지정. 기본은 무손실 스트림 복사이고 실제로 어느 키프레임부터 잘리는지 알려 줘요. 프레임 단위로 정확하게 자르려면 `--precise`(재인코딩)
- `concat` — 코덱, 해상도, 픽셀 포맷, 프레임레이트, 오디오 형식을 확인해서 같으면 무손실로 합치고, 다르면 공통 형식으로 재인코딩해요(레터박스로 크기 맞춤, 오디오가 없는 클립엔 무음 추가)
- `gif` — 2단계 팔레트(`palettegen`/`paletteuse`)로 깔끔한 GIF, `--fps`·`--width` 지정 가능
- `thumbs` — 고르게 뽑은 N개 프레임으로 만든 콘택트 시트(`-n`, `--cols`, `--width`)
- `audio extract` / `audio mute` — 출력 확장자(m4a, mp3, wav, flac, opus)로 형식을 정하고, 변환이 필요 없으면 스트림을 그대로 복사해요
- ffmpeg/ffprobe를 `PATH`, `$CLIPCUT_FFMPEG`, `--ffmpeg`/`--ffprobe` 순으로 찾아요
- `-y`를 주지 않으면 기존 파일을 덮어쓰지 않고, 입력 파일 위에 쓰는 것도 막아요
- Windows, macOS, Linux에서 동작해요(순수 Rust, ffmpeg와 ffprobe 필요)

## 설치

[ffmpeg](https://ffmpeg.org)(ffprobe 포함)와 Rust 툴체인이 필요해요.

```sh
cargo build --release
# 실행 파일: target/release/clipcut  (Windows는 clipcut.exe)
```

실행 파일을 `PATH`에 있는 폴더로 복사하세요.

## 사용법

```sh
clipcut info clip.mp4
clipcut trim clip.mp4 -s 1:05 -e 1:20            # 무손실, clip_trim.mp4 생성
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

출력 예시:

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

### 컷 목록 형식

```text
# #, //, ; 로 시작하는 줄은 주석이에요
0:05-0:12      Intro
1:30+20s       Demo          (시작 + 길이)
2:40-end       Outro         (파일 끝까지)
```

한 줄에 `start-end` 또는 `start+duration`을 쓰고, 그 뒤에 라벨을 붙일 수 있어요. 파일 끝까지 쓰려면 대시 뒤에 `end`를 쓰거나 비워 두세요. 구간은 적힌 순서대로 이어 붙여요. `--chapters`를 쓰면 구간마다 라벨 이름으로 챕터가 생겨요(라벨이 없으면 "Part N").

### 참고

- 크기 프리셋은 안전하게 10진 메가바이트(1MB = 1,000,000바이트)를 써요. 앱의 업로드 한도는 바뀔 수 있으니 현재 한도를 꼭 확인하세요. `--size`에는 어떤 값이든 넣을 수 있어요(`8MB`, `8MiB`, `500KB`).
- 일부 메일 서비스는 첨부 파일을 인코딩한 크기(실제 파일보다 큼)로 계산하니, 메일용이라면 한도보다 조금 작게(예: `--size 18MB`) 잡는 게 안전해요.
- `--copy` 모드와 기본 `trim`은 무손실이지만 키프레임 위치에서만 자를 수 있어요. 재인코딩 모드는 프레임 단위로 정확해요.

## 라이선스

[Apache License 2.0](LICENSE-APACHE)과 [MIT 라이선스](LICENSE-MIT) 중 원하는 쪽을 골라 쓸 수 있어요.
