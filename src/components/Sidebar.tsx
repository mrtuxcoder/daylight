import {
  AppWindow,
  BarChart3,
  Clock,
  Globe,
  LayoutDashboard,
  Pause,
  Play,
  Settings,
  Sun,
} from "lucide-react";
import type { DaemonStatus } from "../types/daylight";

export type NavTab =
  | "today"
  | "applications"
  | "websites"
  | "timeline"
  | "reports"
  | "settings";

interface SidebarProps {
  activeTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  daemonStatus: DaemonStatus | null;
  onTogglePause: () => void;
}

const NAV_ITEMS: { id: NavTab; label: string; icon: typeof LayoutDashboard }[] = [
  { id: "today", label: "Today", icon: LayoutDashboard },
  { id: "applications", label: "Applications", icon: AppWindow },
  { id: "websites", label: "Websites", icon: Globe },
  { id: "timeline", label: "Timeline", icon: Clock },
  { id: "reports", label: "Reports", icon: BarChart3 },
  { id: "settings", label: "Settings", icon: Settings },
];

export function Sidebar({
  activeTab,
  onSelectTab,
  daemonStatus,
  onTogglePause,
}: SidebarProps) {
  const isRunning = daemonStatus?.running ?? false;
  const isPaused = daemonStatus?.paused ?? false;

  return (
    <aside className="flex w-60 shrink-0 flex-col border-r border-surface-700/70 bg-surface-900">
      <div className="flex items-center gap-2.5 border-b border-surface-700/60 px-5 py-4">
        <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-blue-500/15 text-blue-400">
          <Sun className="h-5 w-5" />
        </div>
        <div>
          <div className="text-sm font-semibold tracking-tight text-slate-100">
            Daylight
          </div>
          <div className="text-[11px] text-slate-400">Local Screen Time</div>
        </div>
      </div>

      <nav className="flex-1 space-y-1 px-3 py-4">
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const active = activeTab === item.id;
          return (
            <button
              key={item.id}
              onClick={() => onSelectTab(item.id)}
              className={`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-sm font-medium transition-colors ${
                active
                  ? "bg-blue-500/15 text-blue-400"
                  : "text-slate-400 hover:bg-surface-800 hover:text-slate-200"
              }`}
            >
              <Icon className="h-4 w-4" />
              <span>{item.label}</span>
            </button>
          );
        })}
      </nav>

      <div className="border-t border-surface-700/60 p-3">
        <div className="rounded-lg border border-surface-700/70 bg-surface-850 p-3">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <span
                className={`h-2 w-2 rounded-full ${
                  !isRunning
                    ? "bg-rose-500"
                    : isPaused
                    ? "bg-amber-400"
                    : "bg-emerald-400"
                }`}
              />
              <span className="text-xs font-medium text-slate-200">
                {!isRunning
                  ? "Daemon Offline"
                  : isPaused
                  ? "Tracking Paused"
                  : "Tracking Active"}
              </span>
            </div>
            {isRunning && (
              <button
                onClick={onTogglePause}
                title={isPaused ? "Resume tracking" : "Pause tracking"}
                className="rounded-md border border-surface-700 bg-surface-800 p-1 text-slate-300 transition-colors hover:bg-surface-700 hover:text-white"
              >
                {isPaused ? (
                  <Play className="h-3.5 w-3.5" />
                ) : (
                  <Pause className="h-3.5 w-3.5" />
                )}
              </button>
            )}
          </div>
          {daemonStatus?.active_display_name && isRunning && !isPaused && (
            <div className="mt-2 truncate text-[11px] text-slate-400">
              Active: {daemonStatus.active_display_name}
            </div>
          )}
          <div className="mt-1.5 flex items-center gap-1.5 text-[11px] text-slate-500">
            <span
              className={`h-1.5 w-1.5 rounded-full ${
                daemonStatus?.browser_connected
                  ? "bg-cyan-400"
                  : "bg-slate-600"
              }`}
            />
            <span>
              Firefox:{" "}
              {daemonStatus?.browser_connected ? "Connected" : "Disconnected"}
            </span>
          </div>
        </div>
      </div>
    </aside>
  );
}
