# 작업 지시: ④ 연결을 유지한 재페어링 (Re-pair, keep subscription)

Lead: Claude Code 세션(감독). 구현: Dot와 클라우드 서브에이전트(gpt-6.2-astra / ultra).
기준: `cccc` 저장소, 브랜치 `local/dots-session-execution`. 직전 작업(③ 늦은 요청 귀속, 핸들러 문구)의 로컬 커밋 2개 위에서 시작한다. 먼저 `cccc/AGENTS.md`를 읽는다.

## 시작 조건 (어기면 시작하지 말고 보고 후 턴을 닫는다)
- `git -C cccc status --short`가 비어 있다.
- `git -C cccc log --oneline -4`에서 직전 작업의 커밋 2개가 `b18150d` 위에 있다.

## 허용과 금지
작업 1과 같다: `cccc/` 소스 수정, 빌드·타입 검사, 이 브랜치에 로컬 커밋(1~2개). push, 브랜치 조작, rebase/amend/reset, 설치 교체, 데몬·작업 재시작, `~/.cccc` 접근, `cccc/` 밖 수정은 금지. 쓰기 담당 1명, 나머지는 읽기 전용 검토. 경로는 `cccc/` 접두사.

## 문제
Dot를 재시작하면 ChatGPT 호스트 세션 키가 바뀌어 claim이 `conversation_not_paired`로 거절된다. 지금 복구 절차는 Disconnect → Connect → (구독 자격 증명이 바뀌므로) ChatGPT 작업 삭제 → 새 작업 생성 → 핸들러 재수정 → 재개다. 바인딩, 구독, 저장된 작업은 멀쩡한데 세션 키 하나 때문에 전부 다시 만든다.

## 목표
이미 페어링된 Dots 바인딩에 대해, 관리자가 CCCC에서 명시적으로 발급한 일회용 재페어링 코드로 **세션 키만 교체**한다. 바인딩의 group/actor/generation/**revision**, 구독(자격 증명 MAC이 revision에 묶여 있음), 저장된 ChatGPT 작업, 대기 메시지는 그대로 유지한다.

## 설계 요구 (먼저 코드로 확인하고, 다르면 근거와 함께 보고)
1. 발급: 데몬 Dots 연결 연산에 새 동작(예: `repair`)을 추가한다. 관리자 전용 웹 API `POST /api/v1/web-model/dots` `action: "repair"`를 통해서만 호출한다. 조건은 세 가지다: 바인딩이 페어링돼 있음, 열린 실행이 없음(있으면 `delivery_unresolved` 같은 기존 오류로 거절하고 End this turn을 안내), 액터가 일시정지 상태일 필요 없음. 기존 `begin_dots_pairing`은 세션 키가 있으면 `None`을 돌려주므로, 재페어링 전용 경로(예: `begin_dots_repairing`)를 둔다. 후보에 `repair: true`를 표시한다. 코드는 기존과 같이 10분 만료, 일회용.
2. 확인: `cccc_pair`가 재페어링 후보를 받으면, 기존 `confirm_dots_pairing`의 `binding_conflict` 검사(기존 세션 키와 다르면 거절)를 재페어링 후보에 한해 통과시키고, 같은 잠금 안에서 원자적으로 처리한다.
   - `session_key`를 새 값으로 교체한다. 옛 세션은 즉시 권한을 잃는다(세션 경로와 claim 모두).
   - `pairing_id`를 갱신한다.
   - `dots.claim_rejection`을 지운다.
   - revision, epoch, subscription, wake는 바꾸지 않는다. 바꿔야만 한다면 그 이유와 구독이 유지되는 근거를 보고한다.
   - 다른 바인딩이 같은 세션 키를 쓰고 있으면 지금처럼 `binding_conflict`로 거절한다.
3. 지시서: 웹 `change` 핸들러가 `repair` 결과로 짧은 지시문을 돌려준다. 내용은 "이 Dot 대화에서 `cccc_pair`를 `{"code":"…"}`로 한 번 호출하라. 이벤트 작업과 구독은 그대로 두고 새로 만들지 마라. 성공하면 `cccc_connector_status`를 한 번 호출해 paired=true를 확인하라." 정도다. 구독 자격 증명은 포함하지 않는다.
4. UI(Dots 패널의 연결 설정 / 편집 화면 쪽, `DotsActorPanel.tsx`): 페어링된 상태에서 "Re-pair this Dot (keep subscription)" 버튼과 지시문 복사 상자를 둔다. 기존 Disconnect 옆에 두고, 확인창 문구로 "Dot 재시작 등으로 대화가 바뀐 경우에만 사용"이라고 밝힌다. `claim_rejected` 안내 문구(설정 `dotsActor.errors.claimRejected`, chat `webModelDelivery.activity.claim_rejected`)는 Disconnect 대신 Re-pair를 먼저 안내하도록 고친다.
5. 기록: 재페어링 성공 시 감사 모듈(`dots_audit.rs`)에 남길 수 있으면 남긴다(선택). 비밀값은 저장하지 않는다.
6. 업스트림 파일 변경 지점에는 `LOCAL PATCH (re-pair keep subscription)` 주석을 달고, `cccc/AGENTS.md` 로컬 패치 표에 행을 추가한다.

## 보안 기준 (검토 담당이 반드시 확인)
- 관리자만 발급, 일회용, 10분 만료, 사용자가 직접 Dot에 붙여넣는 명시적 승인. 업스트림의 기존 페어링과 같은 신뢰 수준이다.
- 옛 세션 권한이 남는 경로가 없어야 한다(세션 실행 패치 `dots_execution_binding_for_session` 포함).
- 열린 턴이 있을 때는 재페어링하지 않는다.
- 재페어링 후보가 일반 페어링 경로나 다른 액터에 쓰일 수 없어야 한다.

## 검증
- `cargo build --release -p cccc`(cccc_exec_command, `timeout_s` 600), `cccc/web`에서 `npx tsc --noEmit -p tsconfig.json`. 단위 테스트는 NOT RUN.
- 실제 Dot 재시작으로 하는 종단 검증은 Lead가 사용자와 설치 후에 한다. 보고에 그 검증 절차(무엇을 보면 성공인지)를 적어라.

## 보고 형식
1. 커밋 해시와 변경 파일 목록.
2. 설계 요구 1~6과 보안 기준 각각을 처리한 코드 위치(파일:줄). 요구와 다르게 한 부분은 그 이유.
3. 빌드·tsc 결과(명령, 종료 코드, 소요 시간), NOT RUN 항목.
4. 검토 담당의 지적과 처리 결과.
5. Lead가 할 종단 검증 절차.
6. 서브에이전트 수, 지정 모델·추론, CCCC 호출 내역(도구별 성공·실패).
