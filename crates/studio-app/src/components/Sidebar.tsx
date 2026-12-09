import { useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import type { ThemeChoice } from "../lib/theme";
import type { Project } from "../types";
import { ScalesIcon, SettingsIcon, TrashIcon } from "./Icon";

type View = "home" | "project" | "compare" | "settings";

interface SidebarProps {
  projects: Project[];
  view: View;
  selectedProjectId: string | null;
  compareSelection: Set<string>;
  onSelectProject: (id: string) => void;
  onEnterCompare: () => void;
  onExitCompare: () => void;
  onToggleCompare: (id: string) => void;
  onDeleteProject: (id: string) => void;
  themeChoice: ThemeChoice;
  onThemeChoice: (choice: ThemeChoice) => void;
  onOpenSettings: () => void;
  onExitSettings: () => void;
}

const THEME_CHOICES: { value: ThemeChoice; label: string }[] = [
  { value: "system", label: "跟随系统" },
  { value: "light", label: "浅色" },
  { value: "dark", label: "暗色" },
];

function Sidebar({
  projects,
  view,
  selectedProjectId,
  compareSelection,
  onSelectProject,
  onEnterCompare,
  onExitCompare,
  onToggleCompare,
  onDeleteProject,
  themeChoice,
  onThemeChoice,
  onOpenSettings,
  onExitSettings,
}: SidebarProps) {
  const isCompare = view === "compare";
  const isSettings = view === "settings";
  const [confirmId, setConfirmId] = useState<string | null>(null);
  // 触发器自己记：Dialog 的 onCloseAutoFocus 只认 <Dialog.Trigger> 的
  // ref，而这里的垃圾桶不住 Trigger 里（它按行出现，Dialog 在组件根部）
  // ——空 ref 会把焦点还给 body。谁开的，关了送回谁。
  const triggerRef = useRef<HTMLButtonElement | null>(null);



  const confirmName = projects.find((p) => p.project_id === confirmId)?.name ?? "";

  return (
    <aside className="w-64 bg-surface-alt border-r border-line flex flex-col">
      <div className="p-4 border-b border-line">
        <h1 className="text-lg font-bold text-accent">NarrativeStudio</h1>
        <p className="text-xs text-text-muted mt-1">多维叙事分析</p>
      </div>

      <div className="px-3 pt-3 pb-1 text-xs font-semibold uppercase tracking-wide text-text-muted">
        {isCompare ? "对比项目" : "项目"}
      </div>

      <nav className="flex-1 overflow-y-auto px-2 pb-2">
        {projects.length === 0 && (
          <p className="text-xs text-text-muted px-3 py-2">还没有项目。</p>
        )}
        {projects.map((p) => {
          const active = isCompare
            ? compareSelection.has(p.project_id)
            : selectedProjectId === p.project_id;
          return (
            <div key={p.project_id} className="group relative mb-1">
              <button
                onClick={() =>
                  isCompare ? onToggleCompare(p.project_id) : onSelectProject(p.project_id)
                }
                aria-current={!isCompare && !isSettings && active ? "page" : undefined}
                className={`w-full text-left px-3 py-2 rounded-md transition-colors flex items-center gap-2 ${
                  !isCompare ? "pr-8" : ""
                } ${
                  active
                    ? "bg-fill text-text underline decoration-accent decoration-2 underline-offset-4"
                    : "text-text-muted hover:text-text hover:bg-fill/50"
                }`}
              >
                {isCompare && (
                  <span
                    aria-hidden
                    className={`inline-flex w-5 h-5 shrink-0 items-center justify-center rounded border text-xs ${
                      active ? "border-accent bg-accent text-surface" : "border-line-strong"
                    }`}
                  >
                    {active ? "✓" : ""}
                  </span>
                )}
                <span className="truncate">{p.name}</span>
              </button>
              {!isCompare && (
                <button
                  onClick={(e) => {
                    e.stopPropagation();
                    triggerRef.current = e.currentTarget;
                    setConfirmId(p.project_id);
                  }}
                  className="absolute right-1 top-1/2 -translate-y-1/2 p-1.5 rounded text-text-muted hover:text-bad hover:bg-fill/50 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100 transition-opacity"
                  title="删除项目"
                  aria-label={`删除项目 ${p.name}`}
                >
                  <TrashIcon />
                </button>
              )}
            </div>
          );
        })}
      </nav>

      <div className="p-2 border-t border-line space-y-1">
        <div className="px-3 pb-1">
          <div className="text-xs text-text-muted mb-1">主题</div>
          <div className="grid grid-cols-3 gap-1 rounded-md bg-fill-soft p-1" role="group">
            {THEME_CHOICES.map((c) => (
              <button
                key={c.value}
                onClick={() => onThemeChoice(c.value)}
                aria-pressed={themeChoice === c.value}
                className={`rounded px-1 py-1 text-xs transition-colors ${
                  themeChoice === c.value
                    ? "bg-accent-soft text-accent"
                    : "text-text-muted hover:text-text"
                }`}
              >
                {c.label}
              </button>
            ))}
          </div>
        </div>
        <button
          onClick={isCompare ? onExitCompare : onEnterCompare}
          className={`w-full text-left px-3 py-2 rounded-md transition-colors ${
            isCompare
              ? "bg-accent-soft text-accent"
              : "text-text-muted hover:text-text hover:bg-fill/50"
          }`}
        >
          <ScalesIcon className="mr-2 inline h-4 w-4" />
          {isCompare ? "退出对比" : "对比项目"}
        </button>
        <button
          onClick={isSettings ? onExitSettings : onOpenSettings}
          aria-current={isSettings ? "page" : undefined}
          className={`w-full text-left px-3 py-2 rounded-md transition-colors ${
            isSettings
              ? "bg-accent-soft text-accent"
              : "text-text-muted hover:text-text hover:bg-fill/50"
          }`}
        >
          <SettingsIcon className="mr-2 inline h-4 w-4" />
          {isSettings ? "退出设置" : "设置"}
        </button>
      </div>

      <div className="p-3 border-t border-line text-xs text-text-muted">v0.1.0</div>

      {/* 删除确认住 Dialog 不住行内：焦点陷阱、Esc 关闭、关闭后
          焦点回到触发按钮——这三件手写最容易漏，Radix 白拿。视觉
          仍然说自己的话（token 体系），Dialog 只给行为不给样式。 */}
      <Dialog.Root
        open={confirmId !== null}
        onOpenChange={(open) => {
          if (!open) setConfirmId(null);
        }}
      >
        <Dialog.Portal>
          <Dialog.Overlay className="fixed inset-0 z-40 bg-black/40" />
          <Dialog.Content
            aria-describedby="delete-project-description"
            onCloseAutoFocus={(event) => {
              event.preventDefault();
              triggerRef.current?.focus();
            }}
            className="fixed left-1/2 top-1/2 z-50 w-[calc(100%-3rem)] max-w-sm -translate-x-1/2 -translate-y-1/2 rounded-lg border border-line bg-surface p-4 shadow-xl"
          >
            <Dialog.Title className="text-sm font-semibold text-text">
              删除项目
            </Dialog.Title>
            <Dialog.Description
              id="delete-project-description"
              className="mt-2 text-xs text-text-muted"
            >
              删除「{confirmName}」及其全部导入数据？此操作不可撤销。
            </Dialog.Description>
            <div className="mt-4 flex justify-end gap-2">
              <Dialog.Close asChild>
                <button
                  className="px-3 py-1.5 text-xs rounded-md bg-fill hover:bg-fill-strong text-text-muted"
                >
                  取消
                </button>
              </Dialog.Close>
              <button
                onClick={() => {
                  const id = confirmId;
                  setConfirmId(null);
                  if (id) onDeleteProject(id);
                }}
                className="px-3 py-1.5 text-xs rounded-md bg-bad-solid hover:bg-bad/80 text-bad-on-solid"
              >
                删除
              </button>
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </aside>
  );
}

export default Sidebar;
