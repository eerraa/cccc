// LOCAL PATCH (Dots request audit, fork eerraa/cccc): the Dots panel's view of
// the in-memory record of top-level CCCC requests from the paired Dot session.
// Diagnostic only: calls nested in cccc_code_exec and cloud-side work are not
// visible, and the record resets when CCCC restarts.
import { useTranslation } from "react-i18next";

import type { DotsAuditEntry, DotsAuditView } from "../../services/api";
import { nativeActorCard } from "./NativeActorSections";

function clock(ms: number) {
  return new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

function age(ms: number, now: number) {
  const seconds = Math.max(0, Math.round((now - ms) / 1000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m ${seconds % 60}s`;
  return `${Math.floor(minutes / 60)}h ${minutes % 60}m`;
}

function Row({ entry }: { entry: DotsAuditEntry }) {
  const tone =
    entry.outcome === "ok"
      ? "text-[var(--color-text-secondary)]"
      : entry.outcome === "rejected"
        ? "text-rose-600 dark:text-rose-400"
        : "text-amber-700 dark:text-amber-300";
  return (
    <li className="flex flex-wrap gap-x-2 font-mono text-[11px] leading-relaxed">
      <span className="text-[var(--color-text-muted)]">{clock(entry.ts_ms)}</span>
      <span>{entry.op}</span>
      <span className="font-semibold">{entry.tool}</span>
      {/* LOCAL PATCH (late request attribution): evidence, not a change in status. */}
      {entry.relation && (
        <span className="rounded border px-1 text-[var(--color-text-secondary)]">{entry.relation}</span>
      )}
      <span className={tone}>
        {entry.outcome}
        {entry.code ? ` (${entry.code})` : ""}
      </span>
      <span className="text-[var(--color-text-muted)]">
        {entry.auth} · {entry.duration_ms}ms
      </span>
    </li>
  );
}

export function DotsAuditSection({ audit, active }: { audit: DotsAuditView; active: boolean }) {
  const { t } = useTranslation("settings");
  const now = Date.now();
  const which = active ? "Open turn" : "Last turn";
  const turnLine = !audit.turn_id
    ? t("dotsActor.audit.noTurn", { defaultValue: "No turn observed yet" })
    : audit.last_work_at_ms
      ? t("dotsActor.audit.lastWork", {
          defaultValue:
            "{{which}}: last answered work request {{age}} ago · {{count}} answered work requests observed",
          which,
          age: age(audit.last_work_at_ms, now),
          count: audit.turn_work_count ?? 0,
        })
      : audit.turn_work_count === 0
        ? t("dotsActor.audit.noWork", {
            defaultValue:
              "{{which}}: no answered work request observed since recording started (cloud work is not visible here)",
            which,
          })
        : t("dotsActor.audit.unknownWork", {
            defaultValue: "{{which}}: work requests not known (older turn counters were dropped)",
            which,
          });
  return (
    <section className={`${nativeActorCard} flex flex-col gap-2 px-4 py-3 text-xs`} aria-label="CCCC requests">
      <div className="font-semibold">
        {t("dotsActor.audit.title", { defaultValue: "CCCC requests from this Dot" })}
      </div>
      <p className="text-[var(--color-text-secondary)]">{turnLine}</p>
      {/* LOCAL PATCH (session standing access): work done outside any turn. */}
      {audit.session_work && audit.session_work.count > 0 && audit.session_work.last_at_ms != null && (
        <p className="text-[var(--color-text-secondary)]">
          {t("dotsActor.audit.sessionWork", {
            defaultValue:
              "Outside turns (paired session): last answered work request {{age}} ago · {{count}} observed",
            age: age(audit.session_work.last_at_ms, now),
            count: audit.session_work.count,
          })}
        </p>
      )}
      {audit.late && audit.late.count > 0 && audit.late.last_at_ms != null && (
        <p className="text-amber-700 dark:text-amber-300">
          {t("dotsActor.audit.late", {
            defaultValue:
              "Refused requests after this turn completed: {{count}} (last {{age}} ago). Matched the turn’s credential: {{verified}}. From the paired session, turn inferred: {{probable}}. Only retained requests are counted.",
            count: audit.late.count,
            age: age(audit.late.last_at_ms, now),
            verified: audit.late.verified,
            probable: audit.late.probable,
          })}
        </p>
      )}
      <p className="text-[var(--color-text-muted)]">
        {t("dotsActor.audit.scope", {
          defaultValue:
            "Recorded since {{since}}; resets when CCCC Web restarts. Only top-level requests whose response came back: calls still running, calls inside cccc_code_exec and work done in the cloud are not shown. {{retained}} of up to {{limit}} kept for this connection{{evicted}}; the list shows the latest {{shown}}.",
          since: clock(audit.since_ms),
          retained: audit.retained,
          limit: audit.retained_limit,
          shown: audit.recent_limit,
          evicted: audit.evicted ? `, ${audit.evicted} older dropped` : "",
        })}
      </p>
      {audit.recent.length > 0 ? (
        <details>
          <summary className="cursor-pointer text-[var(--color-text-secondary)]">
            {t("dotsActor.audit.recent", {
              defaultValue: "Recent requests ({{count}})",
              count: audit.recent.length,
            })}
          </summary>
          <ul className="mt-2 flex flex-col gap-0.5">
            {audit.recent.map((entry) => (
              <Row key={entry.req_id} entry={entry} />
            ))}
          </ul>
        </details>
      ) : null}
      {audit.unattributed_rejections.length > 0 ? (
        <details>
          <summary className="cursor-pointer text-rose-600 dark:text-rose-400">
            {t("dotsActor.audit.unattributed", {
              defaultValue: "Refused requests on this connector, caller not identified ({{count}})",
              count: audit.unattributed_rejections.length,
            })}
          </summary>
          <ul className="mt-2 flex flex-col gap-0.5">
            {audit.unattributed_rejections.map((entry) => (
              <Row key={entry.req_id} entry={entry} />
            ))}
          </ul>
        </details>
      ) : null}
    </section>
  );
}
