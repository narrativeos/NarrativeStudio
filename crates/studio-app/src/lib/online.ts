/**
 * 离线状态的最小广播站。
 *
 * 为什么不住 React 状态：断线是 httpInvoke 在桥的深处发现的，那层
 * 够不着 App 的 setState——每个命令自己报错就是一条「读不到」，用户
 * 会看到同一件事说五遍。桥这一层只广播「现在通不通」，界面决定怎么
 * 说一次。
 *
 * 没有依赖、没有钩子：useSyncExternalStore 要的就是这个形状。
 */
let offline = false;
const listeners = new Set<() => void>();

export function isOffline(): boolean {
  return offline;
}

export function setOffline(next: boolean): void {
  if (offline === next) return;
  offline = next;
  for (const listener of listeners) listener();
}

/** 订阅状态变化；返回退订函数。状态没变不广播——轮询每 5 秒戳一次，
 *  不该每 5 秒抖一次 React。 */
export function subscribeOnline(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** 测试后门：把状态收回初始值。 */
export function resetOnline(): void {
  offline = false;
  listeners.clear();
}