# KkaepKit 기술 구성

[기획안](../PROJECT_PLAN.md)의 기능과 [전체 기능 프로토타입](../outputs/kkaepkit-full-prototype.html)을 실제 제품으로 옮기기 위한 기술 선택 문서. 작업 순서와 세부 규격은 [구현 상세 계획](IMPLEMENTATION_PLAN.md)에 기록.

- 외부 자료 확인일: 2026-12-24
- 실제 코드 작성·성능 측정 전 문서. 성능 수치는 전부 목표값

| 상태 표시 | 의미 |
|---|---|
| **확정** | 기획안에서 이미 결정 |
| **제안** | 이 문서에서 추천. 사용자 확인 후 확정 |
| **실험** | 측정·시험 결과로 확정 |

## 1. 요약

| 영역 | 선택 | 상태 |
|---|---|---|
| PC 언어·OS 연결 | Rust + Microsoft `windows` 크레이트 | 확정 |
| PC 프로그램 구성 | 상주 엔진과 설정 창을 별도 프로세스로 분리 | 확정 |
| PC 설정·편집 화면 | Slint | 확정. 실험 E로 확인 |
| 화면 캡처 | Windows.Graphics.Capture | 실험 A |
| 화면 합성 | Direct3D 11 | 제안 → 실험 A |
| 영상 압축 | H.264, Media Foundation 하드웨어 인코더 | 실험 A |
| 통신 보안 | TLS 1.3 상호 인증. PC는 `rustls`, Android는 기본 내장 TLS | 확정 |
| 전송 | TCP 연결 2개(제어·영상 분리) | 제안 → 실험 A |
| PC 입력 | SendInput, 합성 터치·펜 입력 | 실험 B |
| 가상 모니터 | IddCx 기반 드라이버. 자체 구현과 외부 드라이버 비교 | 실험 D |
| USB | adb 방식과 Android 액세서리 방식 비교 | 실험 C |
| Android 언어·화면 | Kotlin + Jetpack Compose. Material 제외 | 확정 |
| Android 영상 | MediaCodec 하드웨어 디코더 + SurfaceView | 확정 |
| 최소 Android | Android 10(API 29) | 확정 |

## 2. 사용자 확정 사항

확정일: 2026-12-24

| 결정 | 확정 내용 | 남은 확인 | 변경 조건 |
|---|---|---|---|
| 암호화 라이브러리 | PC `rustls` + Android 내장 TLS 1.3 | R1 구현 순서 1에서 최초 등록 공격 시험과 공기계의 인증 키 동작 확인 | 인증 키 문제는 키 저장 방식만 변경 |
| PC 화면 도구 | Slint | R1 구현 순서 3 전 실험 E | 한글 입력 또는 화면 재현 실패 시 egui |
| PC 프로세스 분리 | 상주 엔진과 설정 창 분리 | R1 구현 순서 1에서 연결 규격 작성 | 없음 |

R1의 2.1이 PC 화면에서 사각형을 그리는 기능이므로 Slint는 R2 편집기가 아닌 R1 설정 창부터 사용.

## 3. PC

### 3.1 프로세스 구성

| 프로세스 | 역할 | 실행 시점 |
|---|---|---|
| `kkaepkit-engine.exe` | 캡처, 합성, 압축, 통신, 입력, 상태 수집, 설정 저장. 알림 영역 아이콘 | 상주 |
| `kkaepkit.exe` | 프로토타입의 PC 메뉴 14개 표시와 편집 | 사용자가 열 때만 |

- 연결: 현재 사용자만 접근 가능한 이름 있는 파이프.
- 이유: 설정 창의 그래픽 자원이 상주 메모리에 남지 않고, 설정 창이 비정상 종료돼도 폰 연결 유지.
- 비용: 두 프로세스 간 메시지 규격과 버전 확인 필요.
- 메모리 목표 100MB는 상주 엔진 기준으로 측정하고, 설정 창을 연 상태는 별도 기록 권장.

### 3.2 언어·라이브러리

| 용도 | 구성요소 | 확인된 사항 |
|---|---|---|
| Windows API | [`windows`](https://docs.rs/crate/windows/latest) | 확인일 기준 0.101.0. 버전 간 호환이 깨질 수 있어 잠금 파일로 고정 |
| TLS | [`rustls`](https://docs.rs/crate/rustls/latest) | 0.23.49. Apache-2.0·MIT·ISC 중 선택 |
| 암호 연산 | `ring` 기능 선택 | 기본값은 `aws-lc-rs`. [Windows 빌드에 C 컴파일러와 NASM이 필요](https://aws.github.io/aws-lc-rs/requirements/windows.html)하므로 빌드가 단순한 `ring` 추천. 교체 시 코드 변경은 초기화 부분에 한정 |
| 비동기 통신 | `tokio` 단일 스레드 실행기 + `tokio-rustls` | 한 TLS 연결에서 읽기와 쓰기를 동시에 처리. 필요한 기능만 활성화 |
| 설정·제어 메시지 | `serde` + `serde_json` | 설정 파일, 내보내기 파일, 제어 메시지를 같은 형식으로 통일 |
| 인증서 생성 | `rcgen` | 최초 실행 시 PC 전용 자체 서명 인증서 생성. 채택 전 의존성 확인 |

캡처·인코딩을 대신하는 외부 라이브러리는 기획안 원칙대로 미사용. 위 외부 구성요소는 채택 시 라이선스와 의존성을 저장소에 기록.

### 3.3 PC 화면 도구

평가 기준: 프로토타입 재현, 한글 입력, 화면 낭독기, 용량·메모리, 라이선스, Rust 일체성.

| 후보 | 장점 | 단점 | 판단 |
|---|---|---|---|
| **Slint** 1.19.1 | 상태 기반 화면 구성, Rust 일체형, GPU 없이 그리는 렌더러 선택 가능 | 무료 라이선스는 출처 표시 필요. Windows 한글 조합은 직접 확인 필요 | **확정** |
| egui | MIT·Apache-2.0, 구조 단순 | [공식 문서가 배치 제약과 매 프레임 전체 배치를 단점으로 명시](https://github.com/emilk/egui). 글자·간격이 세밀한 프로토타입 재현에 불리 | 1차 대체 |
| WinUI 3 | Windows 기본 모양, 접근성 | Rust용 공식 화면 개발 경로가 약하고 별도 실행 환경 필요 | 제외 |
| 직접 Win32 + Direct2D | 의존성·용량 최소 | 입력창, 접근성, 배치를 모두 직접 구현 | 14개 메뉴 규모에 비해 비용 과다 |
| 웹뷰 | 프로토타입 재사용 | 기획안에서 제외 확정 | 제외 |

**Slint 라이선스** — [무료 라이선스](https://raw.githubusercontent.com/slint-ui/slint/HEAD/LICENSE.md), GPLv3, 상용 중 선택. 무료 선택 시 앱의 정보 화면에 Slint 표시를 넣거나 공개 웹페이지에 배지 게시 필요. [자체 소스는 MIT·Apache-2.0 유지 가능](https://raw.githubusercontent.com/slint-ui/slint/HEAD/FAQ.md). 프로토타입에는 정보 화면이 없으므로 채택 시 추가 필요.

**실험 E. PC 화면 도구 확인** — R1 구현 순서 3 전에 수행.

| 확인 항목 | 통과 조건 |
|---|---|
| 화면 재현 | '화면 조각' 메뉴의 사각형 지정, 크기 조절, 실시간 미리보기 동작 |
| 한글 입력 | Windows 기본 한글 입력기로 조합·수정·삭제 시 글자 누락 없음 |
| 접근성 | 키보드만으로 전체 조작. Windows 내레이터가 버튼 이름과 상태를 읽음 |
| 배율 | Windows 배율 100·150·200%에서 잘림 없음 |
| 용량·자원 | 엔진과 합쳐 실행 파일 10MB 이하 여부, 설정 창 메모리 기록 |
| 창 종료 | 설정 창을 닫으면 해당 프로세스 메모리 완전 반환 |

한글 입력 또는 화면 재현 실패 시 egui로 같은 시험 반복. 용량만 초과하면 도구 교체보다 목표값 재검토 권장.

### 3.4 화면 캡처·합성·압축

| 단계 | 기술 | 근거 및 주의점 |
|---|---|---|
| 창 캡처 | Windows.Graphics.Capture + [`CreateForWindow`](https://learn.microsoft.com/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createforwindow) | Windows 10 1903 이상. 기준 PC 충족 |
| 커서 제외 | [`IsCursorCaptureEnabled`](https://learn.microsoft.com/uwp/api/windows.graphics.capture.graphicscapturesession.iscursorcaptureenabled) | Windows 10 2004 이상 |
| 갱신 제한·변경 영역 | 엔진이 직접 처리 | 캡처 API의 최소 간격·변경 영역 옵션은 문서 목록이 Windows 11 24H2 계열부터 시작. Windows 10 지원 근거 미확인이므로 의존 금지 |
| 합성 | Direct3D 11. 자르기·배치·회전·투명도를 GPU에서 처리 | CPU로 픽셀을 복사하지 않음 |
| 색 변환 | D3D11 비디오 처리기로 BGRA → NV12 | 인코더 입력 형식에 맞춤 |
| 압축 | Media Foundation H.264 하드웨어 인코더 | 하드웨어 인코더 목록을 먼저 조회. 실패 시 제조사 API 직접 호출 |
| 저지연 설정 | [`AVLowLatencyMode`](https://learn.microsoft.com/windows/win32/medfound/h-264-video-encoder), B프레임 0 | Windows 기본 인코더의 B프레임 기본값은 0. 하드웨어 인코더는 실제 출력으로 확인 |
| 소프트웨어 대체(R2) | Windows 기본 H.264 인코더, 720p·15FPS | 프로토타입의 '그래픽 카드 없이 처리 중'과 동일 |

### 3.5 입력·창·상태

| 기능 | 기술 | 제약 |
|---|---|---|
| 마우스·단축키 | SendInput | 관리자 권한 창 불가. 사전 확인 후 사유 표시 |
| 터치·펜 | [CreateSyntheticPointerDevice](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-createsyntheticpointerdevice) | Windows 10 1809 이상. 펜은 동시 1개. [필압 0~1024, 기울기 -90~90도](https://learn.microsoft.com/windows/win32/api/winuser/ns-winuser-pointer_pen_info) |
| 문자 입력 | SendInput 유니코드 | 폰에서 완성된 글자만 전송해 PC 입력기와 충돌 방지 |
| 창 추적 | SetWinEventHook | 이동·크기·제목·활성·종료 이벤트. 주기적 확인은 보조 |
| PC 잠금 | WTS 세션 알림 | 잠금 이벤트에서 영상·입력 즉시 중단 |
| 음량·마이크 | Windows Core Audio | 앱별 세션 단위. 앱 종료 시 항목 제거 |
| 재생 정보·위치 | [Windows 미디어 세션](https://learn.microsoft.com/uwp/api/windows.media.control.globalsystemmediatransportcontrolssession) | 1809 이상. 재생 위치 이동은 성공 여부를 반환하며 앱에 따라 미지원 |
| 클립보드 | Win32 클립보드 + 변경 알림 | 비밀번호 관리자 등의 기록 제외 표시 존중 |
| 성능 수치 | PDH 카운터. GPU 온도는 제조사 라이브러리 | CPU 온도는 안전한 경로가 없으면 미지원 표시 |
| 빌드 실행 | CreateProcess + 작업 개체 | 종료 코드로 성공·실패 판정. 중지 시 하위 프로세스까지 종료 |

### 3.6 가상 모니터(R3)

- Windows의 가상 모니터 표준은 사용자 모드 드라이버인 [IddCx](https://learn.microsoft.com/windows-hardware/drivers/display/indirect-display-driver-model-overview). [Windows 10 22H2는 IddCx 1.5](https://learn.microsoft.com/windows-hardware/drivers/display/iddcx-versions)이므로 1.5 이하 기능만 사용.
- 실험 D에서 자체 드라이버와 외부 드라이버 비교. 실패해도 R1·R2에는 영향 없음.
- 드라이버는 엔진과 별도 구성요소로 유지. 서명은 기획안 18장에서 검토.

## 4. Android

| 용도 | 선택 | 근거 및 주의점 |
|---|---|---|
| 언어·화면 | Kotlin + Compose Foundation·UI. Material 제외 | 확인일 기준 안정판 [Compose BOM 2026.11.01, Kotlin 2.2 이상 필요](https://developer.android.com/blog/posts/jetpack-compose-november-2026-release) |
| 영상 디코딩 | MediaCodec 비동기 방식 + 하드웨어 디코더 | 저지연 옵션은 Android 11 이상에서만 추가 적용 |
| 영상 출력 | SurfaceView | Compose에서는 같은 원리의 `AndroidExternalSurface` 또는 SurfaceView 직접 삽입 중 실험 A에서 선택 |
| 통신 | `SSLSocket` | [Android 10부터 TLS 1.3 기본 활성화](https://developer.android.com/about/versions/10/behavior-changes-all). 앱에 암호화 라이브러리 추가 불필요 |
| 제어 메시지 | `kotlinx.serialization` JSON | 실행 중 타입 분석을 쓰지 않아 R8 축소에 유리 |
| 인증 키 | Android Keystore의 EC 키 | 기준 공기계에서 TLS 인증 동작 확인 필요. 실패 시 Keystore 키로 암호화한 앱 내부 키 사용 |
| 설정 저장 | 앱 전용 JSON 파일. 임시 파일 작성 후 교체 | 저장 항목이 적어 데이터베이스 제외 |
| 기기 탐색(R2) | NsdManager | 수동 주소 입력을 항상 유지 |
| 센서(R4) | SensorManager 자이로·근접 센서 | 미탑재 시 터치패드로 대체 |
| 카메라(R4) | CameraX | R4 착수 시 추가. 앱 용량 변화 확인 |
| 접이식(R3) | Jetpack WindowManager | 접힘 상태와 화면 크기 변화 수신 |
| 용량·시작 속도 | R8, 리소스 축소, Baseline Profile | 릴리스 빌드로만 측정 |

**로컬 네트워크 권한** — [Android 17을 대상으로 빌드한 앱](https://developer.android.com/privacy-and-security/local-network-permission)은 로컬 네트워크 접근 시 별도 사용자 허용 필요. 기준 공기계(Android 10)에는 영향 없음. R1은 대상 버전 36으로 시작하고, 37로 올릴 때 첫 연결 화면에 권한 안내 추가 권장.

## 5. 통신과 보안

### 5.1 전송

| 후보 | 장점 | 단점 | 판단 |
|---|---|---|---|
| **TLS over TCP 2연결** | 양쪽 모두 검증된 구현, 앱 용량 증가 없음, USB에도 같은 방식 적용 | 무선 손실 시 뒤 데이터 대기 | **시작안** |
| QUIC | 손실 대응, 연결 이동 | Android에 라이브러리 추가, 용량·검증 부담 | TCP 미달 시 1차 대체 |
| WebRTC | 손실·대역폭 제어 포함 | 용량이 크고 내부 버퍼 제어가 어려움 | R5 브라우저 접속에서만 검토 |

연결 분리 목적: 영상이 밀려도 버튼·마우스가 먼저 전달되도록 처리. **교체 기준**: 실험 A에서 Wi-Fi 영상 지연이 목표를 넘고, 해상도·전송량을 낮춘 뒤에도 재전송 대기가 주원인으로 확인된 경우.

### 5.2 인증

- PC와 폰이 각자 인증서를 만들고, 최초 연결에서 서로의 지문을 저장.
- 이후 저장된 지문과 정확히 일치하는 기기만 연결. rustls는 [서버](https://docs.rs/rustls/latest/rustls/client/danger/trait.ServerCertVerifier.html)·[클라이언트](https://docs.rs/rustls/latest/rustls/server/danger/trait.ClientCertVerifier.html) 검증 방식을 직접 지정 가능. 서명 검증 함수는 반드시 rustls 제공 함수 호출.
- 여섯 자리 숫자는 양쪽 인증서와 난수로 계산. 난수를 공개하기 전에 해시를 먼저 보내, 중간에 끼어든 기기가 숫자를 맞추려고 값을 고르는 행위 차단. 절차는 [구현 상세 계획 5.2](IMPLEMENTATION_PLAN.md#52-최초-등록).
- 이 절차는 블루투스 숫자 비교와 같은 원리의 **설계안**. R1 순서 1에서 공격 시험을 통과하기 전까지 안전하다고 단정하지 않음.
- PC 개인 키는 Windows 사용자 계정으로 암호화(DPAPI)해 저장.

## 6. 개발 환경

| 항목 | PC | Android |
|---|---|---|
| 빌드 | Rust 안정판, MSVC 도구, Windows SDK | Android Studio, Gradle Kotlin DSL |
| 버전 고정 | `Cargo.lock`, `rust-toolchain.toml` | 버전 카탈로그, Gradle Wrapper |
| 정적 검사 | `rustfmt`, `clippy` | Android Lint, Kotlin 컴파일러 경고 |
| 단위 시험 | `cargo test` | JUnit |
| 화면 시험 | 실험 E에서 선택한 도구의 시험 기능 | Compose UI Test |
| 성능 시험 | 엔진 내 구간별 시간 기록 | Macrobenchmark, 구간별 시간 기록 |

버전은 착수일의 안정판으로 고정하고, 단계 도중에는 결함·보안 수정이 있을 때만 변경.

## 7. 교체 기준

| 조건 | 교체 대상 |
|---|---|
| 표준 경로에서 하드웨어 인코더 사용 불가 | GPU 제조사 인코더 직접 호출 |
| 해상도 하향 뒤에도 Wi-Fi 지연 미달 | USB 우선 → QUIC 검토 |
| Android 패킷 처리에서 병목 확인 | 해당 부분만 Rust |
| Compose 특정 화면의 반응·발열 미달 | 해당 화면만 기본 View |
| Slint의 한글 입력·재현 시험 실패 | egui |
| 가상 드라이버 안정성 미달 | 확장 모니터 보류. 복제·화면 조각 유지 |

측정으로 원인이 확인된 부분만 교체. 예상만으로 두 방식을 동시에 구현하지 않음.
