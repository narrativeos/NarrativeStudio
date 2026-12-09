# 前端约定

Web 面的代码住 `crates/studio-app`，桌面壳与浏览器共用同一份。这个文件
说清楚「什么样的新代码算合格」——都是被真浏览器和屏幕阅读器的实际行为
教育出来的，不是从别处抄的。

## 无障碍基线

### 焦点环

全局一条规则（`index.css`）：

```css
:where(button, a, input, select, textarea, [tabindex], [role="checkbox"]):focus-visible { … }
```

用 `:focus-visible` 而不是 `:focus`——鼠标点按钮不该出现环，键盘走到才
出现。组件自己不要再画第二套环；要改环的样子，改这条全局规则的 token。

### 图标按钮与 SVG

- 图标按钮必须有 `aria-label`，写「删除项目 <名字>」这种带宾语的话，
  不写「删除」。图标本身不进无障碍树。
- 有信息量的图表 SVG 挂 `role="img"` + 中文 `aria-label`，把屏幕阅读器
  用户看不到的那句话写成描述——「共 N 个位置，最高点在……」而不是
  「折线图」。一条线只表示什么、不代表什么，写在 label 里
  （RelationshipGraph 是范本）。
- 装饰性 SVG 直接 `aria-hidden="true"`。

### 标题层级

h1 全站唯一（侧栏产品名）。页面主标题 h2，页面内小节 h3，小节里的图
h4。跳级不是装饰问题——屏幕阅读器拿标题当目录，目录里出现 h2 直接
跳 h4 就是断章。

### 跳过链接

App 根节点第一个子元素是「跳到主内容」按钮。hash 路由下它**不用
href**——`#main` 会被路由当成新地址——它用 `focus()` 把焦点移进
`<main id="main" tabIndex={-1}>`。键盘用户第一个 Tab 落在它身上。

### 表单错误

错误说给用户听，也要说给屏幕阅读器听：

```tsx
aria-invalid={errors.endpoint ? true : undefined}
aria-describedby={errors.endpoint ? "llm-endpoint-error" : undefined}
// … 输入框下方
<span id="llm-endpoint-error">{errors.endpoint}</span>
```

`aria-invalid` 说「这个不对」，`aria-describedby` 说「不对在哪」，两句
都要，错误只在出错时挂上 describedby（常年指着一条空描述是噪音）。

### 对话框

用 `@radix-ui/react-dialog`，不要手写弹窗。焦点陷阱、Esc 关闭是白拿
的，但**返回焦点不回本触发器**——Modal Dialog 只认 `<Dialog.Trigger>`
的 ref。触发不住在 Trigger 组件里时（比如按行出现的删除按钮），自己
记：

```tsx
const triggerRef = useRef<HTMLButtonElement | null>(null);
// 触发处：triggerRef.current = e.currentTarget;
<Dialog.Content onCloseAutoFocus={(event) => {
  event.preventDefault();          // 别让 Dialog 的空 ref 把焦点还给 body
  triggerRef.current?.focus();
}} … />
```

### 状态播报

异步结果（AI 分析完成、导出成功）出现在用户没盯着的地方时，容器挂
`aria-live="polite"`；失败横幅已有 `role="alert"`。别把每个变化都
broadcast——polite 队列里排三条以上就是噪音。

## 组件库的边界

生产依赖是资产：每引一个包之前先回答「现有代码差在哪，这个包恰好补
的是哪一格」。目前唯一准入的是无头（headless）组件——Radix 给行为
（状态机、无障碍、键盘），不给外观；视觉仍然全走 token。带默认外观的
组件库一格都不进。

## 测试约定

- 没有 testing-library：`createRoot`（react-dom/client）+ `act`（react），
  文件头两行注释与全局标记照抄 `router.test.tsx`。
- 组件测试要 `// @vitest-environment jsdom`。
- jsdom 的 `hashchange` 是排队的——断言前 `await act(async () => …)`。
- 页面测试走 `../lib/api` 的 mock（`vi.mock`），不打真后端。