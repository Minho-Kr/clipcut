# Monetization — clipcut

## English

**Who pays:** streamers, teachers, podcasters, community managers and office workers who regularly need to shrink a clip to fit a chat or email limit, cut dead air from a recording, or assemble highlights — and who do not want to learn ffmpeg or open a full video editor.

**Model:** free CLI (this repo, distributed as a binary) plus a paid **clipcut Pro** desktop app with a drag-and-drop window built on the same core, sold as a one-time license (for example on Gumroad or itch.io; a Microsoft Store listing is possible later). Optional GitHub Sponsors for the CLI.

**Suggested price:** USD 15–19 one-time for Pro (personal), USD 39 for a small-team license. Treat this as a starting point to test, not a researched number.

**Pro ideas:**
1. Drag-and-drop window: drop a file, pick "Discord / Email / KakaoTalk", get a file that fits — with a preview of the quality before the full encode.
2. Visual silence cutter: waveform view with the detected cuts that can be adjusted before rendering, plus batch mode for a whole folder of recordings.
3. Hardware encoders (NVENC / Quick Sync / VideoToolbox) for fast fit-to-size, and saved custom presets per app or per client.

**To do before launch (your steps):**
- [ ] Check the current upload limits of Discord, KakaoTalk and the main mail services, and adjust the presets (`src/fit.rs`) if needed.
- [ ] Decide how users get ffmpeg (separate install vs. bundling). If you bundle it, check the license of the exact ffmpeg build (LGPL vs. GPL builds have different obligations) before distributing.
- [ ] Test on real Windows and macOS machines with real phone and screen recordings.
- [ ] Create the store page (Gumroad / itch.io) and check its current fees and payout terms yourself.
- [ ] Add a short demo GIF to the README (clipcut can make it: `clipcut gif`).
- [ ] Decide on a license-key mechanism for Pro.

## 한국어

**누가 돈을 내나요:** 채팅이나 메일 용량 제한에 맞춰 영상을 자주 줄여야 하는 스트리머, 강사, 팟캐스터, 커뮤니티 매니저, 직장인이에요. ffmpeg를 배우거나 무거운 편집기를 열고 싶지 않은 분들이에요.

**수익 모델:** 무료 CLI(이 저장소, 바이너리로 배포)와 같은 코어로 만든 드래그 앤 드롭 데스크톱 앱 **clipcut Pro**를 일회성 라이선스로 판매해요(예: Gumroad, itch.io, 나중에는 Microsoft Store도 가능). CLI에는 GitHub Sponsors를 선택적으로 붙일 수 있어요.

**제안 가격:** Pro 개인용 일회성 15~19달러, 소규모 팀 라이선스 39달러. 조사된 숫자가 아니라 시험해 볼 출발점으로 봐 주세요.

**Pro 아이디어:**
1. 드래그 앤 드롭 창: 파일을 놓고 "Discord / 메일 / 카카오톡"을 고르면 용량에 맞는 파일이 나와요. 전체 인코딩 전에 화질 미리보기도 제공해요.
2. 시각적 무음 컷: 파형 화면에서 감지된 컷을 렌더링 전에 조정하고, 녹화 폴더 전체를 일괄 처리해요.
3. 하드웨어 인코더(NVENC / Quick Sync / VideoToolbox)로 빠른 용량 맞추기, 앱이나 고객별 사용자 프리셋 저장.

**출시 전에 할 일(직접 하실 단계):**
- [ ] Discord, 카카오톡, 주요 메일 서비스의 현재 업로드 한도를 확인하고 필요하면 프리셋(`src/fit.rs`)을 조정하세요.
- [ ] 사용자가 ffmpeg를 어떻게 받을지 정하세요(별도 설치 또는 동봉). 동봉한다면 배포 전에 해당 ffmpeg 빌드의 라이선스(LGPL 빌드와 GPL 빌드는 의무가 달라요)를 꼭 확인하세요.
- [ ] 실제 Windows와 macOS에서 휴대폰 영상, 화면 녹화로 테스트하세요.
- [ ] 판매 페이지(Gumroad / itch.io)를 만들고, 현재 수수료와 정산 조건은 직접 확인하세요.
- [ ] README에 짧은 데모 GIF를 넣으세요(`clipcut gif`로 만들 수 있어요).
- [ ] Pro용 라이선스 키 방식을 정하세요.
