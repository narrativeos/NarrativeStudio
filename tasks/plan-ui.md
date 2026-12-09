# Plan UI：路由 → 无头组件 → 无障碍基线 → Web 体验

前置判断（与用户对齐过）：**组件库永远不进**——这个 app 的 UI 面小、
AI 铁律要求 UI 说自己的话、生产依赖 4 个是资产。要引的只有两样：
路由（必须）和无头组件（按需）。无头 = 只给行为不给样式，Tailwind
token 体系不受影响。

## 现状底数

- 导航是纯 state：`App.tsx` 的 `view: "home"|"project"|"compare"|"settings"`，
  7 处 `setView`，无 URL、无刷新保持、无深链接、后退键直接关窗
- 无障碍有底子但不成线：14 处 aria/role 散在组件里，无系统约定
- 设置页表单是裸 input：校验、错误归位、焦点管理全手写
- Web 面（S5 已通）：无加载态、服务器掉线的横幅、404 兜底

## 切片（依赖序，每片可独立提交）

### U1: 路由（先做——它解锁深链接，Web 面第一个真实需求）
- [x] 手写 hash 路由，不引 react-router：`lib/router.ts` 纯函数
  （`parseHash` / `buildHash` / `useRoute`），~80 行 + 单测
- [x] 路由表：`#/` 首页 · `#/project/{id}` 分析 · `#/compare?ids=a,b` 对比 ·
  `#/settings` 设置；未知 hash 回 `#/` 不白屏
- [x] App.tsx 的 7 处 `setView` 换成导航函数；`selectProject`/
  `toggleCompare` 写 URL；浏览器前进/后退可用
- [x] 验收：刷新停在原页；把 `#/project/{id}` 发给同事能打开；
  对比选择进 URL（勾选状态可分享）

### U2: 无头组件按需引入（一次一个，用到才装）
- [ ] 拍板：只装 `@radix-ui/react-*` 单包，不装聚合包；React 19 兼容已确认
- [ ] Dialog（第一个）：删除项目的确认框——焦点陷阱、Escape 关闭、
  返回焦点，这三件手写最容易漏
- [ ] Tooltip（第二个，如需要）：图表标签截断处的完整读数
- [ ] 其余（Popover / Select / Tabs）按同样纪律：出现真实缺口才装
- [ ] 永不进：带默认视觉的组件库（shadcn 的组件部分、AntD 等）

### U3: 设置页表单立起来
- [ ] 校验前移：endpoint 必须以 `/chat/completions` 结尾的提示、
  model 非空、key 留空=不修改的显式说明
- [ ] 错误归位到字段（现在是一根横幅）+ 保存成功/失败的明确反馈
- [ ] 表单与 `POST /api/llm/config` 的原话错误联动（400 的 error 直接上屏）

### U4: 无障碍基线（系统性约定，不是一次性修补）
- [ ] 写一份 `docs/frontend.md` 的 a11y 约定：焦点可见环 token、
  图表 SVG 的 `role="img"` + `aria-label` 读数摘要、面板标题层级
  （h1 页面 / h2 区 / h3 卡）、跳过链接
- [ ] 按约定过一遍现有 14 处 aria/role 与手写 SVG 图表，补齐缺口
- [ ] 键盘走查清单进 OPERATIONS.md：不看鼠标能否完成 读列表→分析→
  生成 AI→看报告→设置 全链路

### U5: Web 体验补全（依赖 U1 的路由）
- [ ] http 桥的加载态：探测到服务器但未就绪时的骨架，不是解释页闪烁
- [ ] 服务器掉线横幅：fetch 失败不逐命令报错，一条「API 服务离线」常驻
- [ ] 页面标题跟随路由（`{项目名} · NarrativeStudio`）

## 顺序与工作量

U1（半天）→ U3（半天）→ U2 的 Dialog（2 小时）→ U4（半天）→ U5（半天）。
U2 其余项与 U4 走查随 Web 面验收节奏插空。总计 ~2.5 天，全部有测试门。

## 不做（记录理由）

- **组件库**：见前置判断
- **状态库**：路由进 URL 后，剩下的状态更少——view/selection 都在
  URL，projects/analysis 是请求结果，React state 恰好是正确层
- **SSR / 预渲染**：单人本地工具 + 内网自部署，没有 SEO 与首屏预算问题