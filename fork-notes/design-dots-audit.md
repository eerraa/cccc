# 설계 초안: Dots 작업 호출 감사 기록(B)과 활동 시각(A)

상태: Lead 초안, Dot 리뷰 대기. 구현 전.

## 목표
- B: 페어링된 Dot 세션(Dot와 서브에이전트)이 보낸 CCCC MCP 호출을 비밀값 없이 기록하고 UI에서 본다.
- A: 열린 턴의 "마지막으로 받아들인 작업 호출 시각"을 B에서 파생한다. 침묵은 "최근 활동 미관측"으로만 표시하고 멈춤 판정이나 권한 변경에는 쓰지 않는다.
- 업스트림 파일 변경은 최소로 하고, 기록 저장과 읽기는 새 모듈에 둔다.

## 기록 위치와 시점
- 기록 지점: `crates/cccc-web/src/routes/web_model_connectors.rs` `run_connector_mcp`의 `tools/call` 처리 직후. 모든 MCP 호출이 여기로 들어오고, 응답과 바인딩이 함께 있다.
- 대상:
  - `store::resolve`가 성공하고 `binding.transport == "mcp_events"`인 호출: Dot 세션의 일 가져오기·작업·완료.
  - `resolve`가 거부한 호출: 커넥터에 Dots 바인딩이 있을 때만, 턴 미귀속으로 기록한다(완료 후 거절과 페어링 거절이 보이게).
  - ChatGPT Web(`web_model`)이나 Grok 경로는 기록하지 않는다.
- 저장: `CCCC_HOME/state/dots_audit/<connector_id>.jsonl`. 추가 전용으로 쓰고, 2,000줄을 넘으면 최근 1,000줄만 남기도록 다시 쓴다. 전용 잠금 파일을 둔다. `web_model_connectors.yaml`에는 쓰지 않는다(호출마다 비밀 저장소를 다시 쓰지 않기 위해).

## 항목 스키마 (한 줄 = 한 호출)
| 필드 | 값 |
|---|---|
| `ts_ms` | 서버 수신 시각 |
| `req_id` | 서버가 만든 UUID(G: 한 턴 안의 호출 구분) |
| `turn_id` | 바인딩의 `dots_turn_id`(execution·completion 단계), 없으면 null |
| `stage` | `claim` / `execution` / `completion` / `rejected` |
| `auth` | `token`(actor_token) / `session`(로컬 패치 경로) / `none` |
| `tool` | MCP 도구 이름 |
| `outcome` | `ok` / `tool_error` / `rejected` |
| `code` | 고정 사유 코드만(거부 코드 또는 도구 오류 범주). 자유 텍스트는 넣지 않음 |
| `duration_ms` | 처리 시간 |
| `target` | 선택. 파일 계열 도구(`cccc_file`, `cccc_repo`, `cccc_repo_edit`, `cccc_apply_patch`)는 경로 인자 하나(160자 제한), 명령 계열(`cccc_shell`, `cccc_exec_command`)은 실행 파일 이름만(예: `git`, `pwsh`). 명령 전체·인자·결과·토큰·세션 키는 저장하지 않음 |

## 읽기와 A 파생
- `GET /api/v1/web-model/dots`(웹 `status` 핸들러)가 데몬 응답에 `audit` 필드를 붙인다. 데몬 변경은 없다.
  - `last_work_at_ms`: 현재 열린 턴(`active_turn_id`)에서 `stage=execution`이고 `outcome`이 `ok` 또는 `tool_error`인 마지막 호출. 일 가져오기, 완료, 상태 조회, 거절은 제외.
  - `turn_call_count`: 그 턴의 작업 호출 수.
  - `recent`: 최근 20건(턴 구분 포함).
- 열린 턴이 없으면 마지막 완료 턴(`last_execution.turn_id`) 기준.

## UI (Dots 패널만)
- Task delivery 아래: "마지막 작업 호출: 2분 전 (cccc_repo) · 이번 턴 37건". 오래 조용하면 회색 문구 "최근 CCCC 활동 없음 (클라우드 작업은 보이지 않음)". 주의 색이나 아이콘 변경은 하지 않는다.
- 접을 수 있는 "최근 CCCC 호출" 목록: 시각, 도구, 대상, 결과, 인증 방식, 턴.
- 보존 범위 안내: "CCCC가 받은 호출만 기록. 최근 N건 보존."

## 범위 밖
- C(완료 후 거절의 턴 귀속): 이번에는 `rejected`가 턴 미귀속으로 목록에 보이는 데서 그친다.
- 별도 후보: 설정 지시서(`web_model_dots.rs` `setup_instruction`)의 핸들러 거절 문장을 우리가 합의한 문장으로 바꾸면, 재연결할 때마다 핸들러를 다시 고칠 필요가 없다(작은 별도 패치).
