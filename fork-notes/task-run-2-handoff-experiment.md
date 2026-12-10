# 작업 지시 (실험 2): 핸들러 문구 + ④ 재페어링을 턴 밖에서 수행

Lead: Claude Code 세션(감독). 구현: Dot와 클라우드 서브에이전트(gpt-6.2-astra / ultra).
기준: `cccc` 저장소, 브랜치 `local/dots-session-execution`, HEAD `b55b6c9`(작업 트리 깨끗해야 함). 먼저 `cccc/AGENTS.md`를 읽는다.

이번 실험의 목적은 Preamble 5절 "Handoff turns"를 처음 실제로 써 보는 것이다. 턴 안에서는 진행 보고(ID 포함), 계획, "턴 밖에서 계속" 회신을 보내고 **곧바로 턴을 완료**한다. 그다음 같은 실행에서 서브에이전트로 작업하고, 보고는 `cccc_message_send`(to `user`)로 한다. 이 인스턴스는 턴 밖에서도 페어링된 Dot 세션의 작업 도구 사용을 허용한다(`dots_stage=session`). claim과 완료만 턴이 필요하다.

## 단계 (cccc_task 하나에 체크리스트로 만들고 단계마다 갱신)
1. 시작 조건 확인: `git -C cccc status --short`가 비어 있고 HEAD가 `b55b6c9`.
2. 커밋 A, 핸들러 문구: `cccc/.local/task-late-requests-and-handler.md`의 "작업 2"를 그대로 수행한다(작업 1은 이미 `526bfcc`로 끝났다). 빌드와 tsc 후 로컬 커밋.
3. 커밋 B, ④ 재페어링: `cccc/.local/task-repair-keep-subscription.md`를 수행한다. 이 문서의 "시작 조건"은 이 단계에서 "커밋 A가 HEAD이고 작업 트리가 깨끗함"으로 바꿔 읽는다. 빌드와 tsc 후 로컬 커밋.
4. 최종 보고.

## 허용과 금지
두 지시서와 같다. `cccc/` 소스 수정, 빌드·타입 검사, 이 브랜치에 로컬 커밋만 한다. push, 브랜치 조작, rebase/amend/reset, 설치 교체, CCCC 재시작, `~/.cccc` 접근, `cccc/` 밖 수정은 금지다. 쓰기 담당은 1명, 나머지는 읽기 전용 검토다. 경로에는 `cccc/` 접두사를 붙인다. 빌드는 `cccc_exec_command`(`timeout_s` 600)로 하고, 10분을 넘기면 TIMED OUT으로 보고한다.

## 실험 관측을 위해 반드시 보고할 것
- 턴을 완료한 시각과, 완료 후에도 이 실행이 계속 일했는지 여부(가능하면 완료 직후 첫 턴 밖 호출 시각).
- 서브에이전트 시작, 각 커밋 완료, 실패나 차단을 마일스톤 메시지로 보낸다.
- 실행이 끊겼다가 나중에 이어받게 되면, 어디까지 끝났는지 cccc_task와 git 상태 기준으로 보고한다.
- 최종 보고: 커밋 해시와 변경 파일, 빌드·tsc 결과, NOT RUN, ④ 설계 요구와 보안 기준별 코드 위치, Lead가 할 종단 검증 절차, 서브에이전트 수, 지정 모델·추론, CCCC 호출 내역.
