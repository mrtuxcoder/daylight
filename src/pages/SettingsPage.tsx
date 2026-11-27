import { useEffect, useState } from "react";
import { Download, HardDrive, Plus, Trash2 } from "lucide-react";
import { api } from "../lib/api";
import type {
  AppUsageItem,
  CategoryItem,
  DaemonStatus,
  UserSettings,
  WebsiteUsageItem,
} from "../types/daylight";

interface SettingsPageProps {
  daemonStatus: DaemonStatus | null;
  onTogglePause: () => void;
  onThemeChange: (theme: string) => void;
}

export function SettingsPage({
  daemonStatus,
  onTogglePause,
  onThemeChange,
}: SettingsPageProps) {
  const [settings, setSettings] = useState<UserSettings | null>(null);
  const [categories, setCategories] = useState<CategoryItem[]>([]);
  const [apps, setApps] = useState<AppUsageItem[]>([]);
  const [websites, setWebsites] = useState<WebsiteUsageItem[]>([]);
  const [newCatName, setNewCatName] = useState("");
  const [newCatColor, setNewCatColor] = useState("#3b82f6");
  const [feedback, setFeedback] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [confirmUninstall, setConfirmUninstall] = useState(false);
  const [uninstallDeleteData, setUninstallDeleteData] = useState(false);

  const loadAll = async () => {
    try {
      const [s, c, a, w] = await Promise.all([
        api.getSettings(),
        api.listCategories(),
        api.listApplications(),
        api.listWebsites(),
      ]);
      setSettings(s);
      setCategories(c);
      setApps(a);
      setWebsites(w);
    } catch (e) {
      setFeedback(`Error loading settings: ${String(e)}`);
    }
  };

  useEffect(() => {
    void loadAll();
  }, []);

  const saveSettings = async (next: UserSettings) => {
    setSettings(next);
    onThemeChange(next.theme);
    try {
      await api.updateSettings(next);
      setFeedback("Settings saved.");
    } catch (e) {
      setFeedback(`Failed to save settings: ${String(e)}`);
    }
  };

  const handleCreateCategory = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newCatName.trim()) return;
    try {
      const created = await api.createCategory(newCatName.trim(), newCatColor);
      setCategories((prev) => [...prev, created]);
      setNewCatName("");
      setFeedback(`Created category "${created.name}".`);
    } catch (err) {
      setFeedback(`Failed to create category: ${String(err)}`);
    }
  };

  const handleBackup = async () => {
    try {
      const path = await api.backupDatabase();
      setFeedback(`Database backup saved to: ${path}`);
    } catch (e) {
      setFeedback(`Backup failed: ${String(e)}`);
    }
  };

  const handleExport = async () => {
    try {
      const path = await api.exportAllJson();
      setFeedback(`JSON export saved to: ${path}`);
    } catch (e) {
      setFeedback(`Export failed: ${String(e)}`);
    }
  };

  const handleDeleteAll = async () => {
    try {
      await api.deleteAllData();
      setConfirmDelete(false);
      await loadAll();
      setFeedback("All collected activity data has been deleted.");
    } catch (e) {
      setFeedback(`Delete failed: ${String(e)}`);
    }
  };

  const excludedApps = apps.filter((a) => a.is_excluded);
  const excludedSites = websites.filter((w) => w.is_excluded);

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-xl font-semibold text-slate-100">Settings</h1>
        <p className="text-xs text-slate-400">
          Tracking controls, privacy preferences, categories, and data management
        </p>
      </div>

      {feedback && (
        <div className="rounded-lg border border-blue-500/30 bg-blue-500/10 px-4 py-2.5 text-xs text-blue-200">
          {feedback}
        </div>
      )}

      {/* Tracking Status */}
      <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5">
        <div className="flex items-center justify-between">
          <div>
            <h2 className="text-sm font-medium text-slate-200">
              Background Tracker Status
            </h2>
            <p className="mt-1 text-xs text-slate-400">
              {daemonStatus?.running
                ? daemonStatus.paused
                  ? "Paused — active window events are ignored."
                  : "Running — collecting KDE Wayland activity locally."
                : "Offline — start `daylightd` to collect activity."}
            </p>
          </div>
          {daemonStatus?.running && (
            <button
              onClick={onTogglePause}
              className="rounded-lg border border-surface-700 bg-surface-800 px-3.5 py-1.5 text-xs font-medium text-slate-200 hover:bg-surface-700"
            >
              {daemonStatus.paused ? "Resume Tracking" : "Pause Tracking"}
            </button>
          )}
        </div>
      </div>

      {settings && (
        <>
          {/* General & Idle */}
          <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5 space-y-4">
            <h2 className="text-sm font-medium text-slate-200">
              Tracking &amp; Appearance
            </h2>

            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <label className="block text-xs">
                <span className="text-slate-400">Idle Threshold (seconds)</span>
                <input
                  type="number"
                  min={10}
                  max={3600}
                  value={settings.idle_threshold_seconds}
                  onChange={(e) =>
                    void saveSettings({
                      ...settings,
                      idle_threshold_seconds: Math.max(
                        10,
                        Number(e.target.value) || 60
                      ),
                    })
                  }
                  className="mt-1.5 w-full rounded-lg border border-surface-700 bg-surface-850 px-3 py-1.5 text-slate-200 focus:border-blue-500 focus:outline-none"
                />
              </label>

              <label className="block text-xs">
                <span className="text-slate-400">Theme</span>
                <select
                  value={settings.theme}
                  onChange={(e) =>
                    void saveSettings({ ...settings, theme: e.target.value })
                  }
                  className="mt-1.5 w-full rounded-lg border border-surface-700 bg-surface-850 px-3 py-1.5 text-slate-200 focus:border-blue-500 focus:outline-none"
                >
                  <option value="dark">Dark (Default)</option>
                  <option value="light">Light</option>
                </select>
              </label>
            </div>

            <div className="space-y-2.5 pt-1 text-xs">
              <ToggleRow
                label="Enable desktop activity tracking"
                checked={settings.tracking_enabled}
                onChange={(v) =>
                  void saveSettings({ ...settings, tracking_enabled: v })
                }
              />
              <ToggleRow
                label="Enable Firefox browser tracking"
                checked={settings.browser_tracking_enabled}
                onChange={(v) =>
                  void saveSettings({ ...settings, browser_tracking_enabled: v })
                }
              />
              <ToggleRow
                label="Start background tracker on login (systemd --user)"
                checked={settings.start_on_login}
                onChange={(v) =>
                  void saveSettings({ ...settings, start_on_login: v })
                }
              />
            </div>
          </div>

          {/* Privacy */}
          <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5 space-y-3">
            <h2 className="text-sm font-medium text-slate-200">Privacy</h2>
            <div className="space-y-2.5 text-xs">
              <ToggleRow
                label="Record full page URLs (when disabled, only website domains are stored)"
                checked={settings.privacy_preferences.record_full_url}
                onChange={(v) =>
                  void saveSettings({
                    ...settings,
                    privacy_preferences: {
                      ...settings.privacy_preferences,
                      record_full_url: v,
                    },
                  })
                }
              />
              <ToggleRow
                label="Exclude private / incognito browser windows"
                checked={settings.privacy_preferences.exclude_private_browsing}
                onChange={(v) =>
                  void saveSettings({
                    ...settings,
                    privacy_preferences: {
                      ...settings.privacy_preferences,
                      exclude_private_browsing: v,
                    },
                  })
                }
              />
            </div>
            <div className="pt-2">
              <button
                onClick={() =>
                  void api
                    .installBrowserHost()
                    .then((p) =>
                      setFeedback(`Firefox native messaging host installed at: ${p}`)
                    )
                    .catch((e) => setFeedback(`Failed: ${String(e)}`))
                }
                className="rounded-lg border border-surface-700 bg-surface-850 px-3 py-1.5 text-xs font-medium text-slate-200 hover:bg-surface-800"
              >
                Install / Repair Firefox Native Host
              </button>
            </div>
          </div>
        </>
      )}

      {/* Categories */}
      <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5 space-y-4">
        <h2 className="text-sm font-medium text-slate-200">
          Application Categories
        </h2>
        <div className="flex flex-wrap gap-2">
          {categories.map((cat) => (
            <span
              key={cat.id}
              className="inline-flex items-center gap-2 rounded-full border border-surface-700 bg-surface-850 px-3 py-1 text-xs text-slate-200"
            >
              <span
                className="h-2 w-2 rounded-full"
                style={{ backgroundColor: cat.color }}
              />
              {cat.name}
            </span>
          ))}
        </div>

        <form onSubmit={(e) => void handleCreateCategory(e)} className="flex items-center gap-2">
          <input
            type="text"
            placeholder="New custom category..."
            value={newCatName}
            onChange={(e) => setNewCatName(e.target.value)}
            className="rounded-lg border border-surface-700 bg-surface-850 px-3 py-1.5 text-xs text-slate-200 placeholder-slate-500 focus:border-blue-500 focus:outline-none"
          />
          <input
            type="color"
            value={newCatColor}
            onChange={(e) => setNewCatColor(e.target.value)}
            className="h-8 w-10 cursor-pointer rounded border border-surface-700 bg-surface-850 p-0.5"
          />
          <button
            type="submit"
            className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-blue-500"
          >
            <Plus className="h-3.5 w-3.5" />
            Add Category
          </button>
        </form>
      </div>

      {/* Exclusions */}
      <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5 space-y-3">
        <h2 className="text-sm font-medium text-slate-200">Exclusions</h2>
        {excludedApps.length === 0 && excludedSites.length === 0 ? (
          <p className="text-xs text-slate-500">
            No excluded applications or websites. You can exclude items from the
            Applications or Websites detail pages.
          </p>
        ) : (
          <div className="space-y-2 text-xs">
            {excludedApps.map((app) => (
              <div
                key={app.app_identifier}
                className="flex items-center justify-between rounded-lg border border-surface-700/50 bg-surface-850 px-3 py-2"
              >
                <span className="text-slate-200">
                  App: {app.display_name} ({app.app_identifier})
                </span>
                <button
                  onClick={() =>
                    void api
                      .setApplicationExcluded(app.app_identifier, false)
                      .then(loadAll)
                  }
                  className="text-blue-400 hover:underline"
                >
                  Re-include
                </button>
              </div>
            ))}
            {excludedSites.map((site) => (
              <div
                key={site.domain}
                className="flex items-center justify-between rounded-lg border border-surface-700/50 bg-surface-850 px-3 py-2"
              >
                <span className="text-slate-200">Website: {site.domain}</span>
                <button
                  onClick={() =>
                    void api
                      .setWebsiteExcluded(site.domain, false)
                      .then(loadAll)
                  }
                  className="text-blue-400 hover:underline"
                >
                  Re-include
                </button>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Data Management */}
      <div className="rounded-xl border border-surface-700/70 bg-surface-900 p-5 space-y-4">
        <h2 className="text-sm font-medium text-slate-200">
          Data Backup, Export &amp; Deletion
        </h2>
        <div className="flex flex-wrap items-center gap-3">
          <button
            onClick={() => void handleBackup()}
            className="inline-flex items-center gap-2 rounded-lg border border-surface-700 bg-surface-850 px-3.5 py-2 text-xs font-medium text-slate-200 hover:bg-surface-800"
          >
            <HardDrive className="h-3.5 w-3.5 text-blue-400" />
            Backup SQLite Database
          </button>
          <button
            onClick={() => void handleExport()}
            className="inline-flex items-center gap-2 rounded-lg border border-surface-700 bg-surface-850 px-3.5 py-2 text-xs font-medium text-slate-200 hover:bg-surface-800"
          >
            <Download className="h-3.5 w-3.5 text-emerald-400" />
            Export All Data (JSON)
          </button>

          {!confirmDelete ? (
            <button
              onClick={() => setConfirmDelete(true)}
              className="inline-flex items-center gap-2 rounded-lg border border-rose-500/40 bg-rose-500/10 px-3.5 py-2 text-xs font-medium text-rose-300 hover:bg-rose-500/20"
            >
              <Trash2 className="h-3.5 w-3.5" />
              Delete All Collected Data
            </button>
          ) : (
            <div className="flex items-center gap-2">
              <button
                onClick={() => void handleDeleteAll()}
                className="rounded-lg bg-rose-600 px-3 py-2 text-xs font-medium text-white hover:bg-rose-500"
              >
                Confirm Permanent Delete
              </button>
              <button
                onClick={() => setConfirmDelete(false)}
                className="rounded-lg border border-surface-700 px-3 py-2 text-xs text-slate-300 hover:bg-surface-800"
              >
                Cancel
              </button>
            </div>
          )}
        </div>
      </div>

      {/* Uninstall Daylight */}
      <div className="rounded-xl border border-rose-500/30 bg-surface-900 p-5 space-y-3">
        <h2 className="text-sm font-medium text-rose-300">Uninstall Daylight</h2>
        <p className="text-xs text-slate-400">
          Stops the background daemon, unloads the KWin Wayland script, removes
          the systemd user service, Firefox native host manifest, desktop
          shortcuts, and installed binaries.
        </p>
        <label className="flex cursor-pointer items-center gap-2 text-xs text-slate-300">
          <input
            type="checkbox"
            checked={uninstallDeleteData}
            onChange={(e) => setUninstallDeleteData(e.target.checked)}
            className="h-4 w-4 accent-rose-500"
          />
          <span>Also delete my collected screen-time database and backups</span>
        </label>
        <div className="pt-1">
          {!confirmUninstall ? (
            <button
              onClick={() => setConfirmUninstall(true)}
              className="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3.5 py-2 text-xs font-medium text-rose-300 hover:bg-rose-500/20"
            >
              Uninstall Daylight
            </button>
          ) : (
            <div className="flex items-center gap-2">
              <button
                onClick={() =>
                  void api
                    .uninstallDaylight(uninstallDeleteData)
                    .then((res) =>
                      setFeedback(
                        `Uninstalled (${res.removed_paths.length} items removed). Daylight will now close.`
                      )
                    )
                    .catch((e) => setFeedback(`Uninstall failed: ${String(e)}`))
                }
                className="rounded-lg bg-rose-600 px-3.5 py-2 text-xs font-medium text-white hover:bg-rose-500"
              >
                Confirm Uninstall &amp; Exit
              </button>
              <button
                onClick={() => setConfirmUninstall(false)}
                className="rounded-lg border border-surface-700 px-3 py-2 text-xs text-slate-300 hover:bg-surface-800"
              >
                Cancel
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

function ToggleRow({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <label className="flex cursor-pointer items-center justify-between rounded-lg border border-surface-700/50 bg-surface-850 px-3.5 py-2.5">
      <span className="text-slate-200">{label}</span>
      <input
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        className="h-4 w-4 accent-blue-500"
      />
    </label>
  );
}
