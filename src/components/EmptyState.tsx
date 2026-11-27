import { Activity } from "lucide-react";

interface EmptyStateProps {
  title: string;
  description: string;
}

export function EmptyState({ title, description }: EmptyStateProps) {
  return (
    <div className="flex flex-col items-center justify-center rounded-xl border border-surface-700/70 bg-surface-900/60 px-6 py-14 text-center">
      <div className="mb-4 flex h-12 w-12 items-center justify-center rounded-full border border-surface-700 bg-surface-800 text-blue-400">
        <Activity className="h-6 w-6" />
      </div>
      <h3 className="text-base font-medium text-slate-200">{title}</h3>
      <p className="mt-1.5 max-w-md text-sm text-slate-400">{description}</p>
    </div>
  );
}
