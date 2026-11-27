import { useEffect, useState } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import {
  Bar,
  BarChart,
  Cell,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { EmptyState } from "../components/EmptyState";
import { api } from "../lib/api";
import { formatDuration, shiftIsoDate, todayIsoDate } from "../lib/format";
import type { DashboardReport } from "../types/daylight";

export function TodayPage() {
  const [selectedDate, setSelectedDate] = useState<string>(todayIsoDate());
  const [report, setReport] = useState<DashboardReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  const isToday = selectedDate === todayIsoDate();

  useEffect(() => {
    let active = true;
    const load = async () => {
      try {
        const data = await api.getDashboardReport({
          kind: "custom",
          start_date: selectedDate,
          end_date: selectedDate,
        });
        if (active) {
          setReport(data);
          setError(null);
        }
      } catch (e) {
        if (active) setError(String(e));
      }
    };
    void load();
    const timer = setInterval(() => void load(), 15000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [selectedDate]);

  if (error) {
    return (
      <EmptyState
        title="Unable to load activity data"
        description={`Backend error: ${error}`}
      />
    );
  }

  if (!report) {
    return <div className="text-sm text-slate-400">Loading activity...</div>;
  }

  const diffSeconds =
    report.total_active_seconds - report.yesterday_active_seconds;
  const diffLabel =
    isToday && report.yesterday_active_seconds > 0
      ? `${diffSeconds >= 0 ? "+" : "-"}${formatDuration(Math.abs(diffSeconds))} vs yesterday`
      : isToday
      ? "No data from yesterday"
      : selectedDate;

  const hasData =
    report.total_active_seconds > 0 ||
    report.total_idle_seconds > 0 ||
    report.top_apps.length > 0;

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-semibold text-slate-100">
            {isToday ? "Today" : selectedDate}
          </h1>
          <p className="text-xs text-slate-400">{diffLabel}</p>
        </div>

        <div className="flex items-center gap-1.5 rounded-lg border border-surface-700 bg-surface-900 p-1">
          <button
            onClick={() => setSelectedDate((d) => shiftIsoDate(d, -1))}
            className="rounded-md p-1.5 text-slate-400 hover:bg-surface-800 hover:text-slate-100"
            title="Previous day"
          >
            <ChevronLeft className="h-4 w-4" />
          </button>
          <input
            type="date"
            value={selectedDate}
            max={todayIsoDate()}
            onChange={(e) => e.target.value && setSelectedDate(e.target.value)}
            className="bg-transparent px-2 text-xs font-medium text-slate-200 focus:outline-none"
          />
          <button
            onClick={() =>
              !isToday && setSelectedDate((d) => shiftIsoDate(d, 1))
            }
            disabled={isToday}
            className="rounded-md p-1.5 text-slate-400 hover:bg-surface-800 hover:text-slate-100 disabled:opacity-40"
            title="Next day"
          >
            <ChevronRight className="h-4 w-4" />
          </button>
        </div>
      </div>

      {!hasData ? (
        <EmptyState
          title="No recorded activity for this date"
          description="Start the background tracker (`daylightd`) and switch between applications to see your real-time activity appear here."
        />
      ) : (
        <>
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
            <KpiCard
              label="Total Screen Time"
              value={formatDuration(report.total_active_seconds)}
              sub="Active computer usage"
            />
            <KpiCard
              label="Idle Time"
              value={formatDuration(report.total_idle_seconds)}
              sub="Excluded from active time"
            />
            <KpiCard
              label="App Switches"
              value={String(report.app_switches)}
              sub={`${report.session_count} sessions`}
            />
            <KpiCard
              label="Top Application"
              value={report.most_used_app?.display_name ?? "—"}
              sub={
                report.most_used_app
                  ? formatDuration(report.most_used_app.duration_seconds)
                  : "No sessions"
              }
            />
          </div>

          <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
            <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5 lg:col-span-2">
              <h2 className="mb-4 text-sm font-medium text-slate-200">
                Hourly Activity
              </h2>
              <div className="h-56">
                <ResponsiveContainer width="100%" height="100%">
                  <BarChart
                    data={report.hourly_distribution.map((h) => ({
                      ...h,
                      minutes: Math.round(h.active_seconds / 60),
                    }))}
                  >
                    <XAxis
                      dataKey="label"
                      tick={{ fill: "#64748b", fontSize: 11 }}
                      interval={2}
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
                      formatter={(val: number) => [`${val} min`, "Active"]}
                    />
                    <Bar
                      dataKey="minutes"
                      fill="#3b82f6"
                      radius={[4, 4, 0, 0]}
                    />
                  </BarChart>
                </ResponsiveContainer>
              </div>
            </div>

            <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5">
              <h2 className="mb-4 text-sm font-medium text-slate-200">
                Categories
              </h2>
              {report.category_distribution.length === 0 ? (
                <p className="text-xs text-slate-500">No category data</p>
              ) : (
                <div className="flex flex-col items-center">
                  <div className="h-44 w-full">
                    <ResponsiveContainer width="100%" height="100%">
                      <PieChart>
                        <Pie
                          data={report.category_distribution}
                          dataKey="duration_seconds"
                          nameKey="category_name"
                          innerRadius={42}
                          outerRadius={68}
                          paddingAngle={2}
                        >
                          {report.category_distribution.map((c) => (
                            <Cell key={c.category_name} fill={c.color} />
                          ))}
                        </Pie>
                        <Tooltip
                          contentStyle={{
                            backgroundColor: "#0f1623",
                            borderColor: "#27344d",
                            borderRadius: "8px",
                            fontSize: "12px",
                          }}
                          formatter={(val: number) => formatDuration(val)}
                        />
                      </PieChart>
                    </ResponsiveContainer>
                  </div>
                  <div className="mt-2 w-full space-y-1.5">
                    {report.category_distribution.slice(0, 5).map((cat) => (
                      <div
                        key={cat.category_name}
                        className="flex items-center justify-between text-xs"
                      >
                        <div className="flex items-center gap-2">
                          <span
                            className="h-2.5 w-2.5 rounded-full"
                            style={{ backgroundColor: cat.color }}
                          />
                          <span className="text-slate-300">
                            {cat.category_name}
                          </span>
                        </div>
                        <span className="text-slate-400">
                          {formatDuration(cat.duration_seconds)}
                        </span>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </div>

          <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
            <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5">
              <h2 className="mb-3 text-sm font-medium text-slate-200">
                Top Applications
              </h2>
              <div className="space-y-3">
                {report.top_apps.slice(0, 6).map((app) => {
                  const pct =
                    report.total_active_seconds > 0
                      ? Math.round(
                          (app.duration_seconds / report.total_active_seconds) *
                            100
                        )
                      : 0;
                  return (
                    <div key={app.app_identifier} className="space-y-1">
                      <div className="flex items-center justify-between text-xs">
                        <span className="font-medium text-slate-200">
                          {app.display_name}
                        </span>
                        <span className="text-slate-400">
                          {formatDuration(app.duration_seconds)} ({pct}%)
                        </span>
                      </div>
                      <div className="h-1.5 w-full overflow-hidden rounded-full bg-surface-800">
                        <div
                          className="h-full rounded-full"
                          style={{
                            width: `${Math.max(pct, 2)}%`,
                            backgroundColor: app.category_color,
                          }}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>

            <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5">
              <div className="mb-3 flex items-center justify-between">
                <h2 className="text-sm font-medium text-slate-200">
                  Most-Used Websites
                </h2>
                <span className="text-[11px] text-slate-500">
                  Nested in browser time
                </span>
              </div>
              {report.top_websites.length === 0 ? (
                <p className="text-xs text-slate-500">
                  No browser website visits recorded for this date.
                </p>
              ) : (
                <div className="space-y-2.5">
                  {report.top_websites.slice(0, 6).map((site) => (
                    <div
                      key={site.domain}
                      className="flex items-center justify-between rounded-lg border border-surface-700/50 bg-surface-850 px-3 py-2 text-xs"
                    >
                      <div>
                        <div className="font-medium text-slate-200">
                          {site.domain}
                        </div>
                        <div className="text-[11px] text-slate-500">
                          {site.visit_count} visits
                        </div>
                      </div>
                      <span className="font-medium text-cyan-400">
                        {formatDuration(site.duration_seconds)}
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

function KpiCard({
  label,
  value,
  sub,
}: {
  label: string;
  value: string;
  sub: string;
}) {
  return (
    <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-4">
      <div className="text-xs font-medium text-slate-400">{label}</div>
      <div className="mt-1.5 truncate text-2xl font-semibold tracking-tight text-slate-100">
        {value}
      </div>
      <div className="mt-1 text-[11px] text-slate-500">{sub}</div>
    </div>
  );
}
