import { useEffect, useMemo, useState } from "react";
import { ArrowLeft, Globe } from "lucide-react";
import { EmptyState } from "../components/EmptyState";
import { api } from "../lib/api";
import { formatDuration, formatTime } from "../lib/format";
import type { WebsiteDetailReport, WebsiteUsageItem } from "../types/daylight";

export function WebsitesPage() {
  const [websites, setWebsites] = useState<WebsiteUsageItem[]>([]);
  const [sortAsc, setSortAsc] = useState(false);
  const [selectedDomain, setSelectedDomain] = useState<string | null>(null);
  const [detail, setDetail] = useState<WebsiteDetailReport | null>(null);

  useEffect(() => {
    void api.listWebsites().then(setWebsites).catch(() => {});
  }, []);

  useEffect(() => {
    if (!selectedDomain) {
      setDetail(null);
      return;
    }
    void api.getWebsiteDetail(selectedDomain).then(setDetail).catch(() => {});
  }, [selectedDomain]);

  const sorted = useMemo(() => {
    const copy = [...websites];
    copy.sort((a, b) =>
      sortAsc
        ? a.weekly_seconds - b.weekly_seconds
        : b.weekly_seconds - a.weekly_seconds
    );
    return copy;
  }, [websites, sortAsc]);

  if (selectedDomain && detail) {
    return (
      <div className="space-y-6">
        <button
          onClick={() => setSelectedDomain(null)}
          className="inline-flex items-center gap-2 text-xs font-medium text-slate-400 hover:text-slate-100"
        >
          <ArrowLeft className="h-4 w-4" />
          Back to Websites
        </button>

        <div className="flex items-center justify-between">
          <div>
            <h1 className="text-xl font-semibold text-slate-100">
              {detail.website.domain}
            </h1>
            <p className="text-xs text-slate-400">
              Today: {formatDuration(detail.website.today_seconds)} • 7 Days:{" "}
              {formatDuration(detail.website.weekly_seconds)} •{" "}
              {detail.website.visit_count} visits
            </p>
          </div>
          <button
            onClick={() => {
              void api
                .setWebsiteExcluded(
                  detail.website.domain,
                  !detail.website.is_excluded
                )
                .then(() => api.listWebsites().then(setWebsites))
                .then(() => api.getWebsiteDetail(detail.website.domain))
                .then((d) => d && setDetail(d));
            }}
            className={`rounded-lg border px-3 py-1.5 text-xs font-medium ${
              detail.website.is_excluded
                ? "border-amber-500/40 bg-amber-500/10 text-amber-300"
                : "border-surface-700 bg-surface-800 text-slate-300 hover:bg-surface-700"
            }`}
          >
            {detail.website.is_excluded
              ? "Excluded (Re-include)"
              : "Exclude Domain"}
          </button>
        </div>

        <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5">
          <h2 className="mb-3 text-sm font-medium text-slate-200">
            Visit History
          </h2>
          <div className="space-y-2">
            {detail.recent_visits.map((v) => (
              <div
                key={v.id}
                className="flex items-center justify-between rounded-lg border border-surface-700/50 bg-surface-850 px-3 py-2 text-xs"
              >
                <div className="min-w-0 flex-1 pr-4">
                  <div className="truncate font-medium text-slate-200">
                    {v.page_title || v.domain}
                  </div>
                  <div className="truncate text-[11px] text-slate-500">
                    {formatTime(v.started_at)}
                    {v.ended_at ? ` – ${formatTime(v.ended_at)}` : ""} •{" "}
                    {v.url ?? "Domain-only privacy mode"}
                  </div>
                </div>
                <span className="shrink-0 font-medium text-cyan-400">
                  {formatDuration(v.duration_seconds)}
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
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-semibold text-slate-100">Websites</h1>
          <p className="text-xs text-slate-400">
            Foreground browser activity (subdivision of browser app usage; never
            double-counted)
          </p>
        </div>
        <button
          onClick={() => setSortAsc((v) => !v)}
          className="rounded-lg border border-surface-700 bg-surface-900 px-3 py-1.5 text-xs text-slate-300 hover:bg-surface-800"
        >
          Usage: {sortAsc ? "Low → High" : "High → Low"}
        </button>
      </div>

      {sorted.length === 0 ? (
        <EmptyState
          title="No website visits recorded yet"
          description="Install the Daylight Firefox WebExtension and register the native messaging host (`daylight-ctl install-browser-host`) to track active foreground tabs."
        />
      ) : (
        <div className="overflow-hidden rounded-xl border border-surface-700/70 bg-surface-900">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-surface-700/70 bg-surface-850 text-slate-400">
              <tr>
                <th className="px-4 py-3 font-medium">Domain</th>
                <th className="px-4 py-3 font-medium">Today</th>
                <th className="px-4 py-3 font-medium">7 Days</th>
                <th className="px-4 py-3 font-medium">Avg Visit</th>
                <th className="px-4 py-3 text-right font-medium">Visits</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-surface-700/50">
              {sorted.map((site) => (
                <tr
                  key={site.domain}
                  onClick={() => setSelectedDomain(site.domain)}
                  className="cursor-pointer transition-colors hover:bg-surface-850"
                >
                  <td className="px-4 py-3">
                    <div className="flex items-center gap-2 font-medium text-slate-200">
                      <Globe className="h-3.5 w-3.5 text-cyan-400" />
                      <span>{site.domain}</span>
                    </div>
                  </td>
                  <td className="px-4 py-3 text-slate-300">
                    {formatDuration(site.today_seconds)}
                  </td>
                  <td className="px-4 py-3 font-medium text-cyan-400">
                    {formatDuration(site.weekly_seconds)}
                  </td>
                  <td className="px-4 py-3 text-slate-400">
                    {formatDuration(site.average_visit_seconds)}
                  </td>
                  <td className="px-4 py-3 text-right text-slate-400">
                    {site.visit_count}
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
