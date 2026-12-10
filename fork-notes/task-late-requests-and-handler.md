# 작업 지시: ③ 완료 후 늦은 요청 귀속 + 설정 지시서 핸들러 문구

Lead: Claude Code 세션(감독). 구현: Dot와 클라우드 서브에이전트.
기준: `cccc` 저장소, 브랜치 `local/dots-session-execution`, HEAD `b18150d`. 작업 트리는 깨끗하다. 먼저 `cccc/AGENTS.md`를 읽는다.

## 허용과 금지
- 허용: `cccc/` 안의 소스 수정(cccc_repo_edit / cccc_apply_patch), 빌드와 타입 검사, 이 브랜치에 **로컬 커밋 2개**.
- 금지: push, 브랜치 생성·전환, rebase, amend, reset, 설치된 `cccc.exe` 교체, CCCC 데몬이나 "CCCC Web" 작업 재시작, `~/.cccc` 접근, `cccc/` 밖 수정.
- 쓰기 담당은 서브에이전트 **1명**만 둔다(같은 작업 트리 동시 수정 금지). 다른 서브에이전트는 읽기 전용 검토만 한다.
- 모든 CCCC 도구 경로는 `cccc/` 접두사를 붙인다.

## 작업 1: ③ 완료 후 늦은 요청 귀속 (커밋 1)
현재 `crates/cccc-web/src/routes/dots_audit.rs`의 `record_rejected`는 거절된 요청을 모두 연결기 단위 "호출자 미식별"로 기록한다. 귀속 근거가 있으면 해당 Dot 바인딩 범위에 기록하게 바꾼다. 표시 전용이며, 권한·라우팅·상태 판정은 바꾸지 않는다.

귀속 규칙(근거가 약하면 귀속하지 않는다):
1. 요청에 `actor_token`이 있고, 그 토큰이 현재 실행 또는 마지막 완료 실행(`dots.execution` / `dots.last_execution`)의 이벤트에 대한 실행 자격 증명과 일치하는 경우: 그 턴으로 확정 귀속한다. 그 턴이 이미 완료됐으면 `relation = late_verified`, 아직 열려 있으면 `in_turn`.
   - 코어(`crates/cccc-core/src/web_model_connectors/dots.rs`)에 공개 함수 `dots_token_turn(connector, token) -> Option<String>`를 추가한다. 기존 비공개 `token_matches`를 써서 execution, last_execution 순으로 검사하고 일치한 레코드의 `turn_id`를 돌려준다. 도구 이름과 무관하며 아무 권한도 주지 않는다. `web_model_connectors.rs`의 `pub use dots::{...}`에 추가한다.
2. 토큰이 없고, 요청의 호스트 메타데이터 세션 키(`web_model_connectors::session_key(connector, &request["params"]["_meta"])`)가 이 연결기의 `transport == "mcp_events"` 바인딩(`binding_for_session`)과 일치하는 경우: 페어링된 Dot 세션의 요청으로 확정한다.
   - 열린 실행(`dots.execution.state == "active"`)이 있으면 `in_turn`, 턴은 그 실행의 `turn_id`.
   - 없고 `last_execution.completed_at`(RFC3339)이 30분 이내면 `late_probable`, 턴은 `last_execution.turn_id`(추정).
   - 그 밖에는 `no_turn`, 턴 없음.
3. 그 외(세션 키 없음, 미페어링, 다른 바인딩 등)는 지금처럼 연결기 단위 미식별로 둔다.

구현 지점:
- `record_rejected`가 `request: &Value`를 받게 바꾸고(`web_model_connectors.rs`의 Err 분기 호출부 수정), 위 규칙으로 바인딩 범위 키(`scope_key(connector_id, binding)`)를 구한다. 바인딩 범위로 기록할 때 `Entry`에 `relation: Option<&'static str>`과 `turn_id`를 채운다. 기존 bound 기록에는 `relation: None`.
- 세션 키 계산 오류나 바인딩 조회 실패는 조용히 미식별로 떨어진다. 이 경로에서 패닉이나 응답 변경이 없어야 한다.
- 토큰 원문, 세션 키, 메타데이터는 저장하지 않는다.
- `status`에 `late` 요약을 추가한다. 상태의 대상 턴(`turn_id` 인자)에 대해 `relation`이 `late_verified` 또는 `late_probable`인 기록의 수, 마지막 시각, verified/probable 구분. 링에서 밀려난 기록은 세지 못한다는 한계를 응답 필드나 UI 문구로 밝힌다.
- UI(`web/src/components/webModel/DotsAuditSection.tsx`, 타입은 `web/src/services/api/webModel.ts`): 늦은 요청이 있으면 경고 색 한 줄. 예: "3 requests arrived after this turn completed and were refused (last 2m ago; matched the turn's credential / from the paired session, turn inferred)". 목록 행에 relation 태그. 아이콘 주의 표시나 작업 상태는 바꾸지 않는다.
- 업스트림 파일 변경 지점에는 `LOCAL PATCH (late request attribution)` 주석. `cccc/AGENTS.md` 로컬 패치 표에 행 추가.

## 작업 2: 설정 지시서 핸들러 문구 (커밋 2)
`crates/cccc-web/src/routes/web_model_dots.rs`의 `setup_instruction` 핸들러 본문에서 다음 문장을
"If another call is rejected, report it and stop; do not poll, recover another turn, reconnect or infer another identity."
아래 합의 문장으로 바꾼다.
"If a work call is rejected, stop project work, reply with the exact error (redact credentials), then attempt completion once for the same turn. If reply or completion is rejected, report that failure and stop. Do not poll, recover another turn, reconnect or infer another identity."
- 같은 파일과 `crates/cccc-daemon/src/ops/dots_events/tests.rs` 등에서 이 문구를 검사하는 테스트 기대값이 있으면 함께 고친다(테스트는 실행할 수 없으므로 정적으로 맞춘다).
- `LOCAL PATCH (handler rejection branch)` 주석, AGENTS.md 표 행 추가.

## 검증 (각 커밋 전)
- `cccc_exec_command`로 `cargo build --release -p cccc`(작업 디렉터리 `cccc`, `timeout_s` 600). 10분을 넘기면 TIMED OUT으로 보고하고 커밋하지 않는다.
- `cccc/web`에서 `npx tsc --noEmit -p tsconfig.json`.
- 단위 테스트는 NOT RUN(AGENTS.md 사유).
- 커밋 메시지는 영어, 마지막 줄에 사용한 모델 표기 없이 일반 설명만. 커밋 후 `git -C cccc log --oneline -3`과 `git -C cccc status --short`를 보고한다.

## 보고 형식
1. 커밋 해시 2개와 각 변경 파일 목록.
2. 빌드·tsc 결과(명령, 종료 코드, 소요 시간), NOT RUN 항목.
3. 귀속 규칙별로 어느 코드가 처리하는지 파일:줄.
4. 검토 서브에이전트의 지적과 처리 결과.
5. 서브에이전트 수, 지정 모델·추론, CCCC 호출 내역(도구별 성공·실패).
