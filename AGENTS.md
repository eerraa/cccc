# CCCC 포크 (eerraa/cccc) — 에이전트 진입점

이 저장소는 `ChesterRa/cccc`의 포크이며, 이 PC에 설치된 CCCC(`C:\Users\phyoj\AppData\Local\CCCC\bin\cccc.exe`)의 소스다. 업스트림은 AGENTS.md를 로컬 전용으로 두지만(`.gitignore`), 이 포크는 이 파일만 강제 추적한다.

## 브랜치

| 브랜치 | 의미 |
|---|---|
| `local/dots-session-execution` | 설치본의 기준. 업스트림 태그(현재 `v0.4.70`) + 로컬 패치 커밋들 |
| `archive/*` | 폐기된 시도의 보관본. 설치·병합·rebase 금지 |
| `upstream` 원격 | `ChesterRa/cccc`. 업데이트는 새 태그 위로 `local/*`를 rebase |

## 로컬 패치

| 커밋 | 내용 | 파일 |
|---|---|---|
| `d0944a2` | 활성 Dots 턴 동안 페어링된 Dot 세션(클라우드 서브에이전트 포함)이 `actor_token` 없이 작업 도구 사용 | `crates/cccc-core/src/web_model_connectors{.rs,/dots.rs}`, `crates/cccc-web/src/routes/web_model_connector_store.rs`, `crates/cccc-web/src/routes/web_model_dots.rs` |
| `cda0c5e` + 후속 리뷰 반영 커밋 | 전달된 wake(15분 이내) 뒤의 Dots claim 거절(`conversation_not_paired`, `dots_pairing_changed`)을 그 wake에 묶어 기록. Dots 패널 `error_code=dots_claim_rejected`(실제 전달 오류가 있으면 그것 우선), 멤버의 `web_model_delivery_attention=claim_rejected`(아이콘 주의). 작업 상태(working/idle)는 바꾸지 않음. wake가 claimed·completed·interrupted로 바뀌거나 새 wake·새 페어링이면 해소. 호출자 미식별이라 표시 전용 | `crates/cccc-core/src/web_model_connectors{.rs,/dots.rs}`, `crates/cccc-web/src/routes/web_model_connectors.rs`, `crates/cccc-daemon/src/ops/{dots_events.rs,actor_activity.rs,actor_listing.rs}`, `web/src/components/webModel/DotsActorPanel.tsx`, `web/src/utils/webModelDeliveryStatus.ts`, `web/src/types.ts`, `web/src/services/api/webModel.ts`, `web/src/i18n/locales/en/{settings,chat}.json` |
| `af79757` + `b18150d` (Dots request audit) | 페어링된 Dot 세션의 **최상위** MCP 요청을 웹 프로세스 메모리에 바인딩별(연결·group·actor·generation·revision)로 기록(최근 200건, 턴별 작업 요청 수·마지막 시각). 도구 이름(패턴 통과분)·단계·인증 방식·결과·고정 거절 코드·처리 시간만 저장하고 인자·경로·명령·결과·토큰은 저장하지 않음. `cccc_code_exec` 내부 호출과 클라우드 작업은 보이지 않고, CCCC 재시작 시 초기화. Dots 상태 API의 `audit` 필드와 Dots 패널 섹션으로 표시. 권한·상태 판정에는 쓰지 않음 | `crates/cccc-web/src/routes/{dots_audit.rs,mod.rs,web_model_connectors.rs,web_model_dots.rs}`, `web/src/components/webModel/{DotsAuditSection.tsx,DotsActorPanel.tsx}`, `web/src/services/api/webModel.ts` |
| `526bfcc` (late request attribution) | 거절된 요청만 현재 바인딩의 실행 자격 증명 또는 페어링 세션으로 귀속. 완료한 턴의 자격 증명은 확정, 완료 후 30분 이내의 세션 요청은 추정으로 구분한다. 패널은 보존된 기록만 집계하며, 귀속은 권한·라우팅·작업 상태에 영향을 주지 않는다 | `crates/cccc-core/src/web_model_connectors{.rs,/dots.rs}`, `crates/cccc-web/src/routes/{dots_audit.rs,web_model_connectors.rs}`, `web/src/{components/webModel/DotsAuditSection.tsx,services/api/webModel.ts}` |
| (session standing access) | 활성 턴이 없어도 페어링된 Dot 세션(Dot + 클라우드 서브에이전트)이 작업 도구를 사용(`dots_stage=session`). claim·완료는 제외(턴 필요). 세션 교체, Actor 일시정지·정지(epoch 회전), Group 일시정지·정지 시 소멸. 긴 작업을 턴 밖에서 이어가기 위한 것. ChatGPT Web 연결과 같은 신뢰 수준 | `crates/cccc-core/src/web_model_connectors{.rs,/dots.rs}`, `crates/cccc-web/src/routes/{web_model_connector_store.rs,web_model_dots.rs,dots_audit.rs}`, `crates/cccc-mcp/src/local_tools.rs`, `crates/cccc-daemon/src/ops/operation.rs`, `web/src/components/webModel/DotsAuditSection.tsx`, `web/src/services/api/webModel.ts` |
| (handler rejection branch) | Dots 설정 지시서에서 작업 호출이 거절되면 작업을 중단하고 자격 증명을 가린 오류로 회신한 뒤 같은 턴의 완료를 한 번만 시도한다. 회신 또는 완료가 거절되면 그 실패를 보고하고 중단한다. 기존에 저장된 작업은 변경하지 않는다 | `crates/cccc-web/src/routes/web_model_dots.rs` |
| (re-pair keep subscription) | 관리자가 발급한 10분·일회용 코드로 이미 연결한 Dot의 세션만 교체한다. 발급·확인 시 미완료 턴을 거절하고 바인딩 revision, epoch, native 구독·작업, 대기 wake를 유지한다. 새 Dot에서 확인 후 기존 세션으로 claim·작업 접근은 불가능하다. | `crates/cccc-core/src/web_model_connectors{.rs,/dots.rs,/dots/repair.rs}`, `crates/cccc-daemon/src/ops/{dots_events.rs,dots_events/work.rs,dots_events/tests.rs,web_model_connectors.rs}`, `crates/cccc-mcp/src/code_mode.rs`, `crates/cccc-web/src/routes/{web_model_dots,web_model_connector_session}.rs`, `web/src/components/webModel/DotsActorPanel.tsx`, `web/src/services/api/webModel.ts`, `web/src/i18n/locales/en/{settings,chat}.json` |

- 업스트림 파일은 최소 수정하고, 변경 지점에 `LOCAL PATCH` 주석을 단다. 새 기능은 가능하면 새 파일로 둔다.
- 패치 하나는 커밋 하나로 둔다. 커밋 메시지는 업스트림 관례대로 영어로 쓴다.
- 패치를 추가하거나 바꾸면 위 표를 함께 고친다.

## Dots 관련 읽기 진입점

| 주제 | 위치 |
|---|---|
| 연결기 권한 판정 | `crates/cccc-web/src/routes/web_model_connector_store.rs` `resolve()` |
| Dots 바인딩·토큰·실행 | `crates/cccc-core/src/web_model_connectors/dots.rs` |
| claim·완료·wake | `crates/cccc-daemon/src/ops/dots_events/` |
| 작업 상태(working/idle/waiting) | `crates/cccc-daemon/src/ops/working_state.rs` |
| 연결기 진단 기록 | `crates/cccc-web/src/routes/web_model_connector_activity.rs` |
| Dots 도구 카탈로그·설정 지시서 | `crates/cccc-web/src/routes/web_model_dots.rs` |
| UI: Dots 패널, 아이콘 색 | `web/src/components/webModel/DotsActorPanel.tsx`, `web/src/utils/runtimeRingTone.ts` |
| 문서 | `docs/guide/runtimes.md` (ChatGPT Dots), `docs/guide/web-model-runtime.md` |

## 빌드·검증·설치

| 단계 | 명령·규칙 |
|---|---|
| 빌드 | 저장소 루트에서 `cargo build --release -p cccc` → `target/release/cccc.exe`. 웹 UI 변경은 이 빌드가 `web/`을 npm으로 다시 빌드한다 |
| 웹 타입 검사 | `web/`에서 `npx tsc --noEmit -p tsconfig.json` |
| 단위 테스트 | 이 PC에서는 NOT RUN으로 보고한다. `cccc-pair-core`는 NASM 미설치로 `aws-lc-sys`가 빌드되지 않고, `cccc-pair-web` 테스트는 메모리가 부족하다 |
| 설치 교체 | 사용자 승인 후에만 한다. 순서: `cccc daemon stop` → `Stop-ScheduledTask "CCCC Web"` → 남은 `cccc` 프로세스 종료 → `cccc.exe` 교체(원본 백업 `cccc.exe.orig-0.4.70` 유지) → `Start-ScheduledTask "CCCC Web"` → `cccc status`와 공개 주소 확인 |
| 배포 후 | MCP 도구 설명·스키마를 바꿨다면 사용자가 ChatGPT의 CCCC 플러그인에서 Refresh tools를 해야 한다. 하지 않으면 Dot와 서브에이전트가 옛 설명을 따른다 |

## 금지·승인

- push, merge, rebase, 브랜치 삭제, 설치 교체, 데몬·작업 재시작, `~/.cccc` 상태 변경은 사용자가 명시한 범위에서만 한다.
- `~/.cccc/web_model_connectors.yaml`, `~/.cccc/secrets/`, `web_bootstrap_token`에는 비밀값이 있다. 읽거나 출력하지 않는다. 필요하면 사용자나 Lead에게 비밀값을 가린 요약을 요청한다.
- 분석만 요청받았으면 파일 수정·git 상태 변경·빌드를 하지 않는다.
