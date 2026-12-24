# R0-A 단일 시험 창 전송

실험 전용 PC 송신기와 Android 수신기. 제품과 별도로 실행한다. 개인 LAN에서만 사용한다. 평문 TCP이며 인증 기능은 없다. PC가 생성한 시각·프레임 번호 창만 전송한다. 실사용 창 선택, 원격 제어, 방화벽 변경은 지원하지 않는다.

## 2026-12-24 실기기 결과

Windows 10 19045, RTX 3060 Ti, NVIDIA H.264 Encoder MFT → 2417 MHz Wi-Fi → LG Q51 LM-Q510N, Android 10, OMX.MTK.VIDEO.DECODER.AVC. 1280×720, 30 FPS, H.264 Baseline, 목표 4 Mbps. 시험 창 한 개. USB는 앱 설치와 로그 회수에 사용. Rust 실행 파일 232,448바이트, Android APK 2,116,406바이트. 직접 의존성은 Microsoft windows 0.101.0(MIT 또는 Apache-2.0), Android SDK와 Kotlin 표준 라이브러리. Cargo.lock과 Gradle 설정에 버전 기록.

| 구간 | 입력·디코딩 | 표시 시각 확보 | 총지연 중앙값 | p95 | 최대 |
|---|---:|---:|---:|---:|---:|
| 로컬 파일 예비 시험 | 90 | 86 | 해당 없음 | 해당 없음 | 해당 없음 |
| 10분 예열 포함 629.982초 | 18,900 | 18,896 | 본측정만 집계 | | |
| 마지막 30초 | 900 | 896 | 70.533ms | 80.778ms | 194.370ms |
| 재연결 후 29.982초 | 900 | 896 | 72.836ms | 83.458ms | 322.168ms |

본측정 p95(ms)는 캡처 11.326, 변환 제출 0.507, 인코더 출력 5.662, 전송 5.002, 디코더 출력 40.537, 표시 28.686. 구간별 백분위수의 합과 전체 백분위수는 다르다. 매회 마지막 4프레임의 표시 시각은 확인할 수 없었다. 디코딩 성공과 물리적 화면 표시를 구분한다.

두 연결의 최소 RTT 1.908ms와 1.428ms. 약 661초 사이 시계 차이 변화 3.376ms. 최초 보정값만 적용한 원본은 본측정 전송 지연 최솟값이 -1.804ms여서 그대로 사용할 수 없다. 각 연결의 첫 PC 프레임을 기준으로 두 시계 차이를 선형 보간한 추정값을 표에 사용했다. 재연결 시험은 해당 연결의 최초 보정값으로 계산했다. 원본 CSV는 변경하지 않았다.

자원 표본 27개. PC 작업 집합 59,400,192~62,562,304바이트, 폰 PSS 37,365~40,399KiB, 배터리 온도 24.5~25.3°C. USB 충전 중 29→30%. 예열 중 Slint 빌드 병행. GPU 값은 시스템 전체, CPU 값은 시험 프로세스 누적 초. 실험용 프레임 기록이 메모리에 누적되므로 장시간 제품 메모리 기준 판정에서 제외한다.

단일 창 경로의 초기 지연 목표 충족. 720p30·하드웨어 H.264·TCP 유지 후보. 고속 촬영 기준값 미확보로 물리적 지연 확정 보류. TLS 및 두 조각 부하는 별도 검증 대상이다.

저장소 루트에서 다음 명령으로 재집계한다. 같은 기기에서 시계 재설정 없이 연이어 측정한 경우에만 NextRun을 지정한다.

```powershell
./docs/experiments/Measure-R0.ps1 -Directory docs/experiments/2026-12-24/warm -Skip 18000 -NextRun docs/experiments/2026-12-24/repeat
./docs/experiments/Measure-R0.ps1 -Directory docs/experiments/2026-12-24/repeat
```

## 재현 절차

1. 저장소 루트에서 `cargo build --release --manifest-path pc/Cargo.toml` 실행. PC 폴더의 rust-toolchain.toml을 적용하려면 pc에서 `cargo build --release` 실행 후 루트로 복귀.
2. `pc/target/release/kkaepkit-r0.exe` 실행. 출력 경로의 frame.ppm, sample.h264, sample.kk, pc.csv 확인. 90프레임 파일 시험부터 수행.
3. android 폴더에서 `.\gradlew.bat assembleRelease lintRelease` 실행. 실험용 release APK는 로컬 Android debug 키로 서명된다. 제품 배포용으로 사용하지 않는다.
4. USB 디버깅을 허용한 시험 기기에서 `adb install -r build/outputs/apk/release/KkaepKitR0-release.apk` 실행. 앱을 열고 `adb shell mkdir -p /sdcard/Android/data/dev.kkaepkit.r0/files` 후 PC에서 생성한 sample.kk를 해당 폴더에 adb push로 전송한다. ‘시험 파일 재생’으로 입력·디코딩·표시 수 확인.
5. 폰에서 허용할 PC의 사설 IPv4 주소를 입력한 뒤 ‘Wi-Fi 시험 수신 시작’ 선택. 폰은 Wi-Fi 인터페이스에만 바인딩하고 한 번만 연결을 받는다. 대기 제한 60초. 앱을 백그라운드로 내리면 중단된다.
6. 루트에서 `pc/target/release/kkaepkit-r0.exe <폰 IPv4> --warmup` 실행. 18,900프레임 중 첫 18,000프레임은 예열용. 짧은 시험은 --warmup 생략 시 900프레임. 영상 파일은 첫 900프레임까지만 저장한다.
7. 종료 후 폰의 동일 폴더에서 wifi.csv, sync.txt, device.txt, local.csv를 adb pull로 해당 실행의 PC 결과 폴더에 복사한다. 폰 기록은 다음 동일 시험 시 교체된다.
8. PowerShell에서 `./docs/experiments/Measure-R0.ps1 -Directory <결과폴더> -Skip 18000` 실행. 짧은 시험은 -Skip 생략.

## 해석

- 모든 원본 시간 단위는 μs. PC 시각은 Unix 기준, Android는 단조 시계. 연결 시 8회 중 최소 왕복 시간의 중간점으로 시계 차이를 추정한다. 장시간 드리프트, 비대칭 네트워크, 운영체제의 시각 보정은 오차 요인이다. 음수 전송 지연은 물리적 측정값으로 해석하지 않는다.
- Capture는 시각 갱신 직전부터 새 캡처 프레임 획득까지, ConvertSubmit은 D3D11 색 변환 제출까지, EncoderOutput은 제출 이후 인코더 출력까지다. GPU 완료 대기가 인코더 구간에 포함될 수 있다.
- Transport는 송신 직전부터 수신 앱에서 한 프레임을 다 읽을 때까지다. SocketWrite는 그 안에 포함된다. Decode는 입력 큐 제출부터 출력 회수까지로 수신 루프의 대기도 포함한다.
- Display는 디코더 출력 회수부터 MediaCodec 표시 콜백이 보고한 시각까지다. Total은 PC 갱신 시작부터 이 표시 시각까지의 추정값이다. 콜백이 없는 프레임은 공란으로 남기며 누락 수를 따로 집계한다. 고속 촬영에 의한 물리적 화면 지연과 구분한다.
- 이전·다른 기기의 측정 파일을 섞지 않는다. 측정 종료 후 시험 창과 수신 소켓은 종료된다. 앱 삭제 시 앱 전용 시험 데이터도 삭제된다.
