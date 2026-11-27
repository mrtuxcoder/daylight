import { useEffect, useState } from "react";
import {
  Area,
  AreaChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { EmptyState } from "../components/EmptyState";
import { api } from "../lib/api";
import { formatDuration, todayIsoDate } from "../lib/format";
import type { DashboardReport, DateRangeSpec } from "../types/daylight";

type Preset = "today" | "yesterday" | "last7_days" | "last30_days" | "this_week" | "this_month" | "custom";

export function ReportsPage() {
  const [preset, setPreset] = useState<Preset>("last7_days");
  const [customStart, setCustomStart] = useState(todayIsoDate());
  const [customEnd, setCustomEnd] = useState(todayIsoDate());
  const [report, setReport] = useState<DashboardReport | null>(null);

  useEffect(() => {
    const spec: DateRangeSpec =
      preset === "custom"
        ? { kind: "custom", start_date: customStart, end_date: customEnd }
        : { kind: preset };
    void api.getDashboardReport(spec).then(setReport).catch(() => {});
  }, [preset, customStart, customEnd]);

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold text-slate-100">Reports</h1>
          <p className="text-xs text-slate-400">
            {report
              ? `${report.start_date} to ${report.end_date}`
              : "Historical activity summary"}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {(
            [
              ["today", "Today"],
              ["yesterday", "Yesterday"],
              ["last7_days", "Last 7 Days"],
              ["last30_days", "Last 30 Days"],
              ["this_week", "This Week"],
              ["this_month", "This Month"],
              ["custom", "Custom"],
            ] as [Preset, string][]
          ).map(([key, label]) => (
            <button
              key={key}
              onClick={() => setPreset(key)}
              className={`rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors ${
                preset === key
                  ? "border-blue-500/60 bg-blue-500/15 text-blue-400"
                  : "border-surface-700 bg-surface-900 text-slate-400 hover:text-slate-200"
              }`}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      {preset === "custom" && (
        <div className="flex items-center gap-3 rounded-xl border border-surface-700/70 bg-surface-900 p-3 text-xs">
          <span className="text-slate-400">Range:</span>
          <input
            type="date"
            value={customStart}
            max={todayIsoDate()}
            onChange={(e) => setCustomStart(e.target.value)}
            className="rounded border border-surface-700 bg-surface-850 px-2 py-1 text-slate-200"
          />
          <span className="text-slate-500">to</span>
          <input
            type="date"
            value={customEnd}
            max={todayIsoDate()}
            onChange={(e) => setCustomEnd(e.target.value)}
            className="rounded border border-surface-700 bg-surface-850 px-2 py-1 text-slate-200"
          />
        </div>
      )}

      {!report || report.total_active_seconds === 0 ? (
        <EmptyState
          title="No activity recorded in this date range"
          description="Select another range or run `daylightd` to start collecting local screen time data."
        />
      ) : (
        <>
          <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">
            <Metric label="Total Active" value={formatDuration(report.total_active_seconds)} />
            <Metric label="Daily Average" value={formatDuration(report.daily_average_seconds)} />
            <Metric label="Avg Session" value={formatDuration(report.average_session_seconds)} />
            <Metric label="Longest Session" value={formatDuration(report.longest_session_seconds)} />
          </div>

          <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5">
            <h2 className="mb-4 text-sm font-medium text-slate-200">
              Daily Active Time
            </h2>
            <div className="h-60">
              <ResponsiveContainer width="100%" height="100%">
                <AreaChart
                  data={report.daily_series.map((d) => ({
                    ...d,
                    minutes: Math.round(d.active_seconds / 60),
                  }))}
                >
                  <XAxis
                    dataKey="date"
                    tick={{ fill: "#64748b", fontSize: 11 }}
                    tickFormatter={(v: string) => v.slice(5)}
                    axisLine={false}
                    tickLine={false}
                  />
                  <YAxis
                    tick={{ fill: "#64748b", fontSize: 11 }}
                    axisLine={false}
                    tickLine={false}
                    unit="m"
                  />
                  <Tooltip
                    contentStyle={{
                      backgroundColor: "#0f1623",
                      borderColor: "#27344d",
                      borderRadius: "8px",
                      fontSize: "12px",
                    }}
                    formatter={(v: number) => [`${v} min`, "Active"]}
                  />
                  <Area
                    type="monotone"
                    dataKey="minutes"
                    stroke="#3b82f6"
                    fill="#3b82f6"
                    fillOpacity={0.18}
                  />
                </AreaChart>
              </ResponsiveContainer>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
            <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5">
              <h2 className="mb-3 text-sm font-medium text-slate-200">
                Category Breakdown
              </h2>
              <div className="space-y-2.5 text-xs">
                {report.category_distribution.map((c) => (
                  <div key={c.category_name} className="flex items-center justify-between">
                    <div className="flex items-center gap-2">
                      <span
                        className="h-2.5 w-2.5 rounded-full"
                        style={{ backgroundColor: c.color }}
                      />
                      <span className="text-slate-200">{c.category_name}</span>
                    </div>
                    <span className="text-slate-400">
                      {formatDuration(c.duration_seconds)}
                    </span>
                  </div>
                ))}
              </div>
            </div>

            <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5">
              <h2 className="mb-3 text-sm font-medium text-slate-200">
                Top Websites in Range
              </h2>
              {report.top_websites.length === 0 ? (
                <p className="text-xs text-slate-500">No website visits in this range.</p>
              ) : (
                <div className="space-y-2.5 text-xs">
                  {report.top_websites.slice(0, 6).map((w) => (
                    <div key={w.domain} className="flex items-center justify-between">
                      <span className="text-slate-200">{w.domain}</span>
                      <span className="text-cyan-400">
                        {formatDuration(w.duration_seconds)}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        </>
      )}
    </div>
  );
}

function Metric({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-4">
      <div className="text-xs text-slate-400">{label}</div>
      <div className="mt-1 text-xl font-semibold text-slate-100">{value}</div>
    </div>
  );
}
