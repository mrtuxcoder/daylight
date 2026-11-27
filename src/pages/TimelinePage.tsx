import { useEffect, useState } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { EmptyState } from "../components/EmptyState";
import { api } from "../lib/api";
import {
  formatDuration,
  formatTime,
  shiftIsoDate,
  todayIsoDate,
} from "../lib/format";
import type { TimelineEntry } from "../types/daylight";

export function TimelinePage() {
  const [date, setDate] = useState(todayIsoDate());
  const [entries, setEntries] = useState<TimelineEntry[]>([]);
  const [selected, setSelected] = useState<TimelineEntry | null>(null);

  const isToday = date === todayIsoDate();

  useEffect(() => {
    void api
      .getTimeline(date)
      .then((res) => {
        setEntries(res);
        setSelected(null);
      })
      .catch(() => {});
  }, [date]);

  return (
    <div className="space-y-5">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-semibold text-slate-100">Timeline</h1>
          <p className="text-xs text-slate-400">
            Chronological log of applications, websites, and idle periods
          </p>
        </div>

        <div className="flex items-center gap-1.5 rounded-lg border border-surface-700 bg-surface-900 p-1">
          <button
            onClick={() => setDate((d) => shiftIsoDate(d, -1))}
            className="rounded-md p-1.5 text-slate-400 hover:bg-surface-800 hover:text-slate-100"
          >
            <ChevronLeft className="h-4 w-4" />
          </button>
          <input
            type="date"
            value={date}
            max={todayIsoDate()}
            onChange={(e) => e.target.value && setDate(e.target.value)}
            className="bg-transparent px-2 text-xs font-medium text-slate-200 focus:outline-none"
          />
          <button
            onClick={() => !isToday && setDate((d) => shiftIsoDate(d, 1))}
            disabled={isToday}
            className="rounded-md p-1.5 text-slate-400 hover:bg-surface-800 hover:text-slate-100 disabled:opacity-40"
          >
            <ChevronRight className="h-4 w-4" />
          </button>
        </div>
      </div>

      {entries.length === 0 ? (
        <EmptyState
          title="No timeline events for this date"
          description="Tracked application sessions, website visits, and idle intervals will appear here in chronological order."
        />
      ) : (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
          <div className="space-y-2 lg:col-span-2">
            {entries.map((item) => (
              <button
                key={`${item.kind}-${item.id}`}
                onClick={() => setSelected(item)}
                className={`flex w-full items-center justify-between rounded-xl border px-4 py-3 text-left transition-colors ${
                  selected?.id === item.id
                    ? "border-blue-500/60 bg-surface-850"
                    : "border-surface-700/60 bg-surface-900 hover:bg-surface-850"
                }`}
              >
                <div className="flex min-w-0 items-center gap-3">
                  <span
                    className="h-2.5 w-2.5 shrink-0 rounded-full"
                    style={{ backgroundColor: item.color }}
                  />
                  <div className="min-w-0">
                    <div className="flex items-center gap-2 text-xs font-medium text-slate-200">
                      <span className="truncate">{item.title}</span>
                      <span className="rounded bg-surface-800 px-1.5 py-0.5 text-[10px] uppercase text-slate-400">
                        {item.kind}
                      </span>
                    </div>
                    <div className="truncate text-[11px] text-slate-500">
                      {formatTime(item.started_at)}
                      {item.ended_at ? ` – ${formatTime(item.ended_at)}` : ""}{" "}
                      • {item.subtitle || "No title"}
                    </div>
                  </div>
                </div>
                <span className="ml-3 shrink-0 text-xs font-medium text-slate-300">
                  {formatDuration(item.duration_seconds)}
                </span>
              </button>
            ))}
          </div>

          <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5">
            <h2 className="mb-3 text-sm font-medium text-slate-200">
              Event Details
            </h2>
            {!selected ? (
              <p className="text-xs text-slate-500">
                Select any timeline entry to inspect its recorded timestamps and
                metadata.
              </p>
            ) : (
              <dl className="space-y-3 text-xs">
                <div>
                  <dt className="text-slate-500">Type</dt>
                  <dd className="mt-0.5 font-medium capitalize text-slate-200">
                    {selected.kind}
                  </dd>
                </div>
                <div>
                  <dt className="text-slate-500">Name / Domain</dt>
                  <dd className="mt-0.5 font-medium text-slate-200">
                    {selected.title}
                  </dd>
                </div>
                <div>
                  <dt className="text-slate-500">Window / Page Title</dt>
                  <dd className="mt-0.5 break-words text-slate-300">
                    {selected.subtitle || "—"}
                  </dd>
                </div>
                <div>
                  <dt className="text-slate-500">Start</dt>
                  <dd className="mt-0.5 text-slate-300">
                    {new Date(selected.started_at).toLocaleString()}
                  </dd>
                </div>
                <div>
                  <dt className="text-slate-500">End</dt>
                  <dd className="mt-0.5 text-slate-300">
                    {selected.ended_at
                      ? new Date(selected.ended_at).toLocaleString()
                      : "Ongoing"}
                  </dd>
                </div>
                <div>
                  <dt className="text-slate-500">Active Duration</dt>
                  <dd className="mt-0.5 font-medium text-blue-400">
                    {formatDuration(selected.duration_seconds)}
                  </dd>
                </div>
              </dl>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
