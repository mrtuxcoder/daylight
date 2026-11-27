import { useEffect, useMemo, useState } from "react";
import { ArrowLeft, Search } from "lucide-react";
import {
  Bar,
  BarChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { EmptyState } from "../components/EmptyState";
import { api } from "../lib/api";
import { formatDuration, formatTime } from "../lib/format";
import type { AppDetailReport, AppUsageItem, CategoryItem } from "../types/daylight";

type SortKey = "usage" | "name" | "sessions";

export function ApplicationsPage() {
  const [apps, setApps] = useState<AppUsageItem[]>([]);
  const [categories, setCategories] = useState<CategoryItem[]>([]);
  const [search, setSearch] = useState("");
  const [sortBy, setSortBy] = useState<SortKey>("usage");
  const [selectedAppId, setSelectedAppId] = useState<string | null>(null);
  const [detail, setDetail] = useState<AppDetailReport | null>(null);
  const [renameInput, setRenameInput] = useState("");

  const refreshApps = () => {
    void api.listApplications().then(setApps).catch(() => {});
  };

  useEffect(() => {
    refreshApps();
    void api.listCategories().then(setCategories).catch(() => {});
  }, []);

  useEffect(() => {
    if (!selectedAppId) {
      setDetail(null);
      return;
    }
    void api
      .getAppDetail(selectedAppId)
      .then((d) => {
        setDetail(d);
        if (d) setRenameInput(d.app.display_name);
      })
      .catch(() => {});
  }, [selectedAppId]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    const list = apps.filter(
      (a) =>
        a.display_name.toLowerCase().includes(q) ||
        a.app_identifier.toLowerCase().includes(q)
    );
    list.sort((a, b) => {
      if (sortBy === "name") return a.display_name.localeCompare(b.display_name);
      if (sortBy === "sessions") return b.session_count - a.session_count;
      return b.weekly_seconds - a.weekly_seconds;
    });
    return list;
  }, [apps, search, sortBy]);

  if (selectedAppId && detail) {
    return (
      <div className="space-y-6">
        <button
          onClick={() => setSelectedAppId(null)}
          className="inline-flex items-center gap-2 text-xs font-medium text-slate-400 hover:text-slate-100"
        >
          <ArrowLeft className="h-4 w-4" />
          Back to Applications
        </button>

        <div className="flex flex-wrap items-center justify-between gap-4">
          <div>
            <h1 className="text-xl font-semibold text-slate-100">
              {detail.app.display_name}
            </h1>
            <p className="text-xs text-slate-400">
              {detail.app.app_identifier} • {detail.app.category_name}
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2 text-xs">
            <input
              type="text"
              value={renameInput}
              onChange={(e) => setRenameInput(e.target.value)}
              className="rounded-lg border border-surface-700 bg-surface-900 px-2.5 py-1.5 text-slate-200 focus:border-blue-500 focus:outline-none"
            />
            <button
              onClick={() => {
                if (!renameInput.trim()) return;
                void api
                  .renameApplication(detail.app.app_identifier, renameInput)
                  .then(() => {
                    refreshApps();
                    return api.getAppDetail(detail.app.app_identifier);
                  })
                  .then((d) => d && setDetail(d));
              }}
              className="rounded-lg border border-surface-700 bg-surface-800 px-3 py-1.5 font-medium text-slate-200 hover:bg-surface-700"
            >
              Rename
            </button>
            <select
              value={
                categories.find((c) => c.name === detail.app.category_name)?.id ??
                ""
              }
              onChange={(e) => {
                const catId = Number(e.target.value);
                if (!catId) return;
                void api
                  .setApplicationCategory(detail.app.app_identifier, catId)
                  .then(() => {
                    refreshApps();
                    return api.getAppDetail(detail.app.app_identifier);
                  })
                  .then((d) => d && setDetail(d));
              }}
              className="rounded-lg border border-surface-700 bg-surface-900 px-2.5 py-1.5 text-slate-200 focus:outline-none"
            >
              {categories.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
            <button
              onClick={() => {
                void api
                  .setApplicationExcluded(
                    detail.app.app_identifier,
                    !detail.app.is_excluded
                  )
                  .then(() => {
                    refreshApps();
                    return api.getAppDetail(detail.app.app_identifier);
                  })
                  .then((d) => d && setDetail(d));
              }}
              className={`rounded-lg border px-3 py-1.5 font-medium ${
                detail.app.is_excluded
                  ? "border-amber-500/40 bg-amber-500/10 text-amber-300"
                  : "border-surface-700 bg-surface-800 text-slate-300 hover:bg-surface-700"
              }`}
            >
              {detail.app.is_excluded ? "Excluded (Re-include)" : "Exclude App"}
            </button>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-4 lg:grid-cols-5">
          <StatBox label="Today" value={formatDuration(detail.daily_seconds)} />
          <StatBox label="7 Days" value={formatDuration(detail.weekly_seconds)} />
          <StatBox label="30 Days" value={formatDuration(detail.monthly_seconds)} />
          <StatBox
            label="Avg Session"
            value={formatDuration(detail.average_session_seconds)}
          />
          <StatBox
            label="Longest Session"
            value={formatDuration(detail.longest_session_seconds)}
          />
        </div>

        <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5">
          <h2 className="mb-4 text-sm font-medium text-slate-200">
            Last 14 Days Usage
          </h2>
          <div className="h-52">
            <ResponsiveContainer width="100%" height="100%">
              <BarChart
                data={detail.daily_chart.map((d) => ({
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
                />
                <Bar
                  dataKey="minutes"
                  fill={detail.app.category_color || "#3b82f6"}
                  radius={[4, 4, 0, 0]}
                />
              </BarChart>
            </ResponsiveContainer>
          </div>
        </div>

        <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5">
          <h2 className="mb-3 text-sm font-medium text-slate-200">
            Recent Sessions
          </h2>
          <div className="space-y-2">
            {detail.recent_sessions.map((s) => (
              <div
                key={s.id}
                className="flex items-center justify-between rounded-lg border border-surface-700/50 bg-surface-850 px-3 py-2 text-xs"
              >
                <div className="min-w-0 flex-1 pr-4">
                  <div className="truncate font-medium text-slate-200">
                    {s.window_title || "(Untitled window)"}
                  </div>
                  <div className="text-[11px] text-slate-500">
                    {formatTime(s.started_at)}
                    {s.ended_at ? ` – ${formatTime(s.ended_at)}` : " (Active)"} •{" "}
                    {s.status}
                  </div>
                </div>
                <span className="shrink-0 font-medium text-slate-200">
                  {formatDuration(s.duration_seconds)}
                </span>
              </div>
            ))}
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold text-slate-100">Applications</h1>
          <p className="text-xs text-slate-400">
            Desktop applications tracked on KDE Plasma Wayland
          </p>
        </div>

        <div className="flex items-center gap-2">
          <div className="relative">
            <Search className="absolute left-2.5 top-2 h-3.5 w-3.5 text-slate-500" />
            <input
              type="text"
              placeholder="Filter apps..."
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              className="rounded-lg border border-surface-700 bg-surface-900 py-1.5 pl-8 pr-3 text-xs text-slate-200 placeholder-slate-500 focus:border-blue-500 focus:outline-none"
            />
          </div>
          <select
            value={sortBy}
            onChange={(e) => setSortBy(e.target.value as SortKey)}
            className="rounded-lg border border-surface-700 bg-surface-900 px-3 py-1.5 text-xs text-slate-200 focus:outline-none"
          >
            <option value="usage">Sort by Usage</option>
            <option value="name">Sort by Name</option>
            <option value="sessions">Sort by Sessions</option>
          </select>
        </div>
      </div>

      {filtered.length === 0 ? (
        <EmptyState
          title="No applications recorded yet"
          description="Once `daylightd` records desktop window activity, all discovered applications will appear here."
        />
      ) : (
        <div className="overflow-hidden rounded-xl border border-surface-700/70 bg-surface-900">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-surface-700/70 bg-surface-850 text-slate-400">
              <tr>
                <th className="px-4 py-3 font-medium">Application</th>
                <th className="px-4 py-3 font-medium">Category</th>
                <th className="px-4 py-3 font-medium">Today</th>
                <th className="px-4 py-3 font-medium">7 Days</th>
                <th className="px-4 py-3 text-right font-medium">Sessions</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-surface-700/50">
              {filtered.map((app) => (
                <tr
                  key={app.app_identifier}
                  onClick={() => setSelectedAppId(app.app_identifier)}
                  className="cursor-pointer transition-colors hover:bg-surface-850"
                >
                  <td className="px-4 py-3">
                    <div className="font-medium text-slate-200">
                      {app.display_name}
                    </div>
                    <div className="text-[11px] text-slate-500">
                      {app.app_identifier}
                    </div>
                  </td>
                  <td className="px-4 py-3">
                    <span className="inline-flex items-center gap-1.5 rounded-full border border-surface-700 bg-surface-800 px-2.5 py-0.5 text-[11px] text-slate-300">
                      <span
                        className="h-1.5 w-1.5 rounded-full"
                        style={{ backgroundColor: app.category_color }}
                      />
                      {app.category_name}
                    </span>
                  </td>
                  <td className="px-4 py-3 text-slate-300">
                    {formatDuration(app.today_seconds)}
                  </td>
                  <td className="px-4 py-3 font-medium text-slate-100">
                    {formatDuration(app.weekly_seconds)}
                  </td>
                  <td className="px-4 py-3 text-right text-slate-400">
                    {app.session_count}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}

function StatBox({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-4">
      <div className="text-[11px] text-slate-400">{label}</div>
      <div className="mt-1 text-lg font-semibold text-slate-100">{value}</div>
    </div>
  );
}
