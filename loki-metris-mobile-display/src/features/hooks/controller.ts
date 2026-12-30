import type { HookLayout } from "../../shared/contracts/panel";

/** 应用装配层持有 Hook 页码；导航切走再回来时保留，不执行 I/O。 */
export interface PanelController {
  // 跨导航保留的页码，挂载时由 HooksPane 管理响应式状态。
  hookPage: number;
  // 上一次生效的布局，用于检测布局切换
  layout: HookLayout | null;
}
// 创建控制器，初始为第 0 页、无布局
export function createPanelController(): PanelController {
  // 控制器：页码与布局
  return { hookPage: 0, layout: null };
}
