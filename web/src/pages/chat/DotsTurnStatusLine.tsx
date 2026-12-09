// LOCAL PATCH (fork eerraa/cccc, branch local/dots-session-execution):
// attention-only line above the composer for ChatGPT Dots members. Upstream's
// tile tone never marks a Dots member: an open turn stays "working" however
// long it lasts (a stopped cloud run looks like normal work), and a failed or
// partial last turn is shown only inside the Dots panel. Reads the same
// admin-only state the Dots panel polls; renders nothing for viewers without
// connection access and nothing while everything is normal.
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import * as api from "../../services/api";
import type { DotsActorState } from "../../services/api";
import type { Actor } from "../../types";
import { classNames } from "../../utils/classNames";
import { formatMessageTimestamp } from "../../utils/time";

const POLL_MS = 5_000;
const STALL_SECONDS = 10 * 60;

type Props = {
  groupId: string;
  runtimeActors: Actor[];
  onOpenRuntimeActor: (actorId: string) => void;
};

export function DotsTurnStatusLine({ groupId, runtimeActors, onOpenRuntimeActor }: Props) {
  const dotsActors = useMemo(
    () =>
      runtimeActors
        .filter((actor) => actor.runtime === "chatgpt_dots" && actor.enabled !== false)
        .map((actor) => ({ id: actor.id, label: actor.title || actor.id })),
    [runtimeActors],
  );
  if (!groupId || dotsActors.length === 0) return null;
  return (
    <div className="pointer-events-auto mb-1 flex flex-col items-center gap-0.5">
      {dotsActors.map((actor) => (
        <DotsTurnLine
          key={`${groupId}/${actor.id}`}
          groupId={groupId}
          actorId={actor.id}
          label={actor.label}
          onOpen={onOpenRuntimeActor}
        />
      ))}
    </div>
  );
}

function DotsTurnLine({
  groupId,
  actorId,
  label,
  onOpen,
}: {
  groupId: string;
  actorId: string;
  label: string;
  onOpen: (actorId: string) => void;
}) {
  const { t } = useTranslation("chat");
  const [state, setState] = useState<DotsActorState | null>(null);
  const [denied, setDenied] = useState(false);

  useEffect(() => {
    let cancelled = false;
    let loading = false;
    const load = () => {
      if (loading || (typeof document !== "undefined" && document.hidden)) return;
      loading = true;
      void api
        .fetchDotsActorState(groupId, actorId)
        .then((response) => {
          if (cancelled) return;
          if (!response.ok) {
            const status = response.error?.httpStatus;
            if (status === 401 || status === 403) setDenied(true);
            return;
          }
          if (response.result.group_id !== groupId || response.result.actor_id !== actorId) return;
          setState(response.result);
          setDenied(false);
        })
        .catch(() => undefined)
        .finally(() => {
          loading = false;
        });
    };
    load();
    const timer = window.setInterval(load, POLL_MS);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [groupId, actorId]);

  if (denied || !state) return null;

  const active = Boolean(state.active_turn_id);
  const elapsed = Math.max(0, Math.floor(state.active_turn_elapsed_seconds || 0));
  const stalled = active && elapsed >= STALL_SECONDS;
  const pending = state.pending_count || 0;
  const last = state.last_execution;

  // Attention only. Normal work and normal completion are already visible
  // through the member tile and the Dot's reply; this line appears only for
  // what upstream does not surface outside the panel: a turn open long enough
  // that the cloud run may have stopped, a last turn that did not complete
  // normally, or a connection error code.
  const lastAbnormal = !active && Boolean(last) && last?.status !== "done";
  if (!stalled && !lastAbnormal && !state.error_code) return null;

  let text: string;
  let tone: "busy" | "warn" | "ok" | "bad" | "idle";
  if (active) {
    const minutes = Math.floor(elapsed / 60);
    const seconds = elapsed % 60;
    const age = minutes > 0 ? `${minutes}m ${seconds}s` : `${seconds}s`;
    text = stalled
      ? t("dotsTurnLine.stalled", {
          defaultValue: "turn open for {{age}} - the Dot run may have stopped; open to check or end the turn",
          age,
        })
      : t("dotsTurnLine.working", { defaultValue: "working - turn claimed {{age}} ago", age });
    tone = stalled ? "warn" : "busy";
  } else if (last) {
    const when = formatMessageTimestamp(last.completed_at);
    const status = t(`dotsTurnLine.status.${last.status}`, {
      defaultValue:
        { done: "completed", partial: "partially completed", failed: "failed", cancelled: "cancelled" }[
          last.status
        ] || last.status,
    });
    text = t("dotsTurnLine.last", { defaultValue: "last turn {{status}} · {{when}}", status, when });
    tone = last.status === "done" ? "ok" : last.status === "partial" ? "warn" : "bad";
  } else {
    text = t("dotsTurnLine.none", { defaultValue: "no turn yet" });
    tone = "idle";
  }
  if (!active && pending > 0) {
    text += t("dotsTurnLine.pending", { defaultValue: " · {{count}} queued", count: pending });
  }
  if (state.error_code) {
    text += ` · ${state.error_code}`;
    if (tone === "ok" || tone === "idle") tone = "warn";
  }

  return (
    <button
      type="button"
      onClick={() => onOpen(actorId)}
      title={state.active_turn_id || last?.turn_id || undefined}
      className={classNames(
        "max-w-full truncate rounded border px-2 py-0.5 text-[11px] leading-[1.3] focus-visible:outline-2",
        "border-[var(--color-border-secondary)] bg-[var(--color-bg-primary)] hover:bg-[var(--glass-tab-bg)]",
        tone === "busy" && "text-[var(--color-text-primary)]",
        tone === "ok" && "text-[var(--color-text-secondary)]",
        tone === "idle" && "text-[var(--color-text-tertiary)]",
        tone === "warn" && "border-amber-500/60 text-amber-600 dark:text-amber-400",
        tone === "bad" && "border-red-500/60 text-red-600 dark:text-red-400",
      )}
      data-dots-turn-line={actorId}
    >
      <span className="font-semibold">{label}</span>
      <span className="text-[var(--color-text-tertiary)]">: </span>
      {active && !stalled ? <span aria-hidden="true">● </span> : null}
      <span>{text}</span>
    </button>
  );
}
